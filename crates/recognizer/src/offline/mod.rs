//! Offline recognition for one upright RGB8 line. See ADR 0021.
mod features;
mod render;
pub use features::image_features;
pub use render::{render_ink, vertical_spread, Raster, RenderOptions, SPREAD_PX};

use crate::decode::{greedy_path, log_softmax, Alphabet, BeamOptions};
use crate::{
    ctc::add_product,
    v2::{self, ImageSource, Region, Span},
    weights::Weights,
    Model, SpanKind,
};

struct Layer {
    weight: Vec<f32>,
    bias: Vec<f32>,
}

impl Layer {
    // At the first and last frame, skip the weights covering zero padding.
    fn apply(&self, input: &[f32], width: usize, conv: bool) -> Result<Vec<f32>, &'static str> {
        let frames = input.len() / width;
        let channels = self.bias.len();
        let mut output = vec![0.; channels * frames];
        let radius = usize::from(conv);
        for (i, row) in output.chunks_exact_mut(channels).enumerate() {
            row.copy_from_slice(&self.bias);
            let start = i.saturating_sub(radius);
            let end = (i + radius + 1).min(frames);
            let offset = radius.saturating_sub(i) * width * channels;
            add_product(
                row,
                &input[start * width..end * width],
                &self.weight[offset..],
            );
            for value in row {
                if !value.is_finite() {
                    return Err("non-finite projection");
                }
                if conv {
                    *value = value.max(0.);
                }
            }
        }
        Ok(output)
    }
}

/// A compact convolutional line encoder with the online CTC alphabet.
pub struct OfflineRecognizer {
    layers: Vec<Layer>,
    head: Layer,
    alphabet: Alphabet,
    model: Model,
    languages: Vec<String>,
}

impl OfflineRecognizer {
    /// Load the strip-ctc-v1 safetensors and matching UTF-8 alphabet.
    pub fn from_bytes(bytes: &[u8], alphabet: &[u8]) -> Result<Self, &'static str> {
        let source = Weights::read(bytes, alphabet)?;
        let classes = source.alphabet.classes().len();
        if source.field("architecture")? != "strip-ctc-v1"
            || source.field("features")? != "rgb-strip-v1"
            || source.count() != 10
            || source.alphabet.blank() != classes - 1
        {
            return Err("unsupported image model");
        }
        let layer = |name: &str, out: usize, inputs: usize| -> Result<Layer, &'static str> {
            Ok(Layer {
                weight: source
                    .tensor(&format!("{name}.weight"), &[out, inputs])?
                    .pack(),
                bias: source.tensor(&format!("{name}.bias"), &[out])?.pack(),
            })
        };
        let mut layers = Vec::new();
        for i in 0..4 {
            layers.push(layer(
                &format!("conv{i}"),
                80,
                3 * if i == 0 { 64 } else { 80 },
            )?);
        }
        let head = layer("head", classes, 80)?;
        Ok(Self {
            layers,
            head,
            alphabet: source.alphabet,
            model: source.model,
            languages: source.languages,
        })
    }

    /// The CTC classes, shared with the online reader.
    pub fn alphabet(&self) -> &Alphabet {
        &self.alphabet
    }

    /// Natural log probabilities of an upright packed RGB8 line, one row per
    /// four-pixel frame, in the layout of [Alphabet::n_best] and
    /// [Alphabet::ctc_score].
    pub fn log_probs(
        &self,
        rgb: &[u8],
        width: usize,
        height: usize,
    ) -> Result<Vec<f32>, &'static str> {
        let frames = image_features(rgb, width, height)?;
        let mut scores = self.logits(&frames)?;
        log_softmax(&mut scores, self.alphabet.classes().len());
        Ok(scores)
    }

    /// Row-major unnormalized scores for a preprocessed line.
    pub fn logits(&self, frames: &[[f32; 64]]) -> Result<Vec<f32>, &'static str> {
        if frames.is_empty() || frames.len() > 1024 {
            return Err("invalid image frame count");
        }
        let mut x = self.layers[0].apply(frames.as_flattened(), 64, true)?;
        for layer in &self.layers[1..] {
            x = layer.apply(&x, 80, true)?;
        }
        self.head.apply(&x, 80, false)
    }

    /// Use width one without language resources for greedy decoding.
    /// `options.output_type` masks classes as for pen input (ADR 0026).
    /// Each highlight estimates a CTC emission strip in original pixels.
    pub fn recognize(
        &self,
        rgb: &[u8],
        image: &ImageSource,
        language: &str,
        options: BeamOptions<'_>,
    ) -> Result<v2::Recognition, &'static str> {
        options.validate()?;
        let options = options.effective();
        if image.orientation != 0
            || !self
                .languages
                .iter()
                .any(|tag| tag.eq_ignore_ascii_case(language))
        {
            return Err("unsupported orientation or language");
        }
        let frames = image_features(rgb, image.width as usize, image.height as usize)?;
        let mut scores = self.logits(&frames)?;
        let classes = self.alphabet.classes().len();
        log_softmax(&mut scores, classes);
        let scores = self.alphabet.mask(&scores, options.output_type);
        let rows = scores.chunks_exact(classes);
        let candidate = |path: &[usize], score| {
            let mut text = String::new();
            let mut spans = Vec::new();
            for (c, run) in self.alphabet.runs(path) {
                text.push(c);
                let start = spans.len() as u32;
                let x = 4 * run.start as u32;
                let end = (4 * run.end as u32).min(image.width);
                let polygon = vec![[x, 0], [end, 0], [end, image.height], [x, image.height]];
                spans.push(Span {
                    kind: SpanKind::Character,
                    chars: start..start + 1,
                    ink: vec![],
                    regions: vec![Region { polygon }],
                });
            }
            v2::Candidate { text, score, spans }
        };
        let candidates = if options.is_greedy() {
            let c = candidate(&greedy_path(rows).collect::<Vec<_>>(), 1.);
            if c.text.is_empty() {
                vec![]
            } else {
                vec![c]
            }
        } else {
            self.alphabet
                .search(rows, options, false, |_, score, path| {
                    Ok(candidate(path, score))
                })?
        };
        let result = v2::Recognition {
            version: v2::RESULT_VERSION,
            partial: false,
            model: self.model.clone(),
            language: language.into(),
            image: Some(image.clone()),
            candidates,
        };
        result.validate_for(None, Some(image))?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_paths_link_repeats_to_original_partial_frames() {
        // Pass a central stroke straight through four convolution layers.
        let layers = (0..4)
            .map(|i| {
                let width = if i == 0 { 64 } else { 80 };
                let mut weight = vec![0.; 3 * width * 80];
                weight[(width + if i == 0 { 16 } else { 0 }) * 80] = 1.;
                Layer {
                    weight,
                    bias: vec![0.; 80],
                }
            })
            .collect();
        let mut weight = vec![0.; 2 * 80];
        weight[0] = 40.;
        let model = OfflineRecognizer {
            layers,
            head: Layer {
                weight,
                bias: vec![0., 5.],
            },
            alphabet: Alphabet::from_bytes("é\n<blank>\n".as_bytes()).unwrap(),
            model: Model {
                id: "test".into(),
                version: "1".into(),
            },
            languages: vec!["fr".into()],
        };
        let source = ImageSource {
            id: "crop".into(),
            revision: "v1".into(),
            width: 9,
            height: 64,
            orientation: 0,
        };
        let mut rgb = vec![255; 9 * 64 * 3];
        for x in [0, 8] {
            rgb[3 * (32 * 9 + x)..][..3].fill(0);
        }
        for width in [1, 4] {
            let options = BeamOptions {
                width,
                max_candidates: 1,
                ..Default::default()
            };
            let result = model.recognize(&rgb, &source, "fr", options).unwrap();
            result.validate_for(None, Some(&source)).unwrap();
            let c = &result.candidates[0];
            assert_eq!(c.text, "éé");
            assert_eq!(c.spans[1].chars, 1..2);
            assert!(c.spans.iter().all(|s| s.ink.is_empty()));
            assert_eq!(
                c.spans[1].regions[0].polygon,
                [[8, 0], [9, 0], [9, 64], [8, 64]]
            );
        }
    }
}
