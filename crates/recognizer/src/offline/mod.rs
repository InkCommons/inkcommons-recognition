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
    /// With `dilation` d > 0: a width-three convolution over frames i - d, i
    /// and i + d (previous, current, next), skipping the taps that fall on
    /// zero padding, then ReLU. With d = 0: one affine map per frame (head).
    fn apply(
        &self,
        input: &[f32],
        width: usize,
        dilation: usize,
    ) -> Result<Vec<f32>, &'static str> {
        let frames = input.len() / width;
        let channels = self.bias.len();
        let block = width * channels;
        let frame = |j: usize| &input[j * width..(j + 1) * width];
        let mut output = vec![0.; channels * frames];
        for (i, row) in output.chunks_exact_mut(channels).enumerate() {
            row.copy_from_slice(&self.bias);
            if dilation == 0 {
                add_product(row, frame(i), &self.weight);
            } else {
                let taps = [i.checked_sub(dilation), Some(i), Some(i + dilation)];
                for (k, j) in taps.into_iter().enumerate() {
                    if let Some(j) = j.filter(|&j| j < frames) {
                        add_product(row, frame(j), &self.weight[k * block..(k + 1) * block]);
                    }
                }
            }
            for value in row {
                if !value.is_finite() {
                    return Err("non-finite projection");
                }
                if dilation > 0 {
                    *value = value.max(0.);
                }
            }
        }
        Ok(output)
    }
}

/// A supported convolutional layout (ADR 0021): identifier, channels per
/// convolution and the dilation of each convolution.
struct Layout {
    architecture: &'static str,
    channels: usize,
    dilations: &'static [usize],
}

const LAYOUTS: [Layout; 2] = [
    Layout {
        architecture: "strip-ctc-v1",
        channels: 80,
        dilations: &[1, 1, 1, 1],
    },
    // M7.7b: receptive field of 29 frames (116 px) instead of 9.
    Layout {
        architecture: "strip-ctc-v2",
        channels: 96,
        dilations: &[1, 1, 2, 2, 4, 4],
    },
];

/// A compact convolutional line encoder with the online CTC alphabet.
pub struct OfflineRecognizer {
    /// Each convolution with its dilation.
    layers: Vec<(Layer, usize)>,
    head: Layer,
    alphabet: Alphabet,
    model: Model,
    languages: Vec<String>,
}

impl OfflineRecognizer {
    /// Load strip-ctc-v1 or strip-ctc-v2 safetensors and the matching UTF-8
    /// alphabet.
    pub fn from_bytes(bytes: &[u8], alphabet: &[u8]) -> Result<Self, &'static str> {
        let source = Weights::read(bytes, alphabet)?;
        let classes = source.alphabet.classes().len();
        let architecture = source.field("architecture")?;
        let layout = LAYOUTS
            .iter()
            .find(|l| l.architecture == architecture)
            .ok_or("unsupported image model")?;
        if source.field("features")? != "rgb-strip-v1"
            || source.count() != 2 * (layout.dilations.len() + 1)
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
        let c = layout.channels;
        let mut layers = Vec::new();
        for (i, &dilation) in layout.dilations.iter().enumerate() {
            let inputs = 3 * if i == 0 { 64 } else { c };
            layers.push((layer(&format!("conv{i}"), c, inputs)?, dilation));
        }
        let head = layer("head", classes, c)?;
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
        let mut x = frames.as_flattened().to_vec();
        let mut width = 64;
        for (layer, dilation) in &self.layers {
            x = layer.apply(&x, width, *dilation)?;
            width = layer.bias.len();
        }
        self.head.apply(&x, width, 0)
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
    fn dilated_convolution_matches_a_direct_sum_with_zero_padding() {
        // Weight row k (input index, then output channel) as packed by
        // `Tensor::pack`: [previous | current | next] blocks of `width`.
        let (width, channels, frames) = (3, 2, 7);
        let weight: Vec<f32> = (0..3 * width * channels)
            .map(|i| ((i * 7919) % 23) as f32 / 23. - 0.5)
            .collect();
        let input: Vec<f32> = (0..width * frames)
            .map(|i| ((i * 104_729) % 17) as f32 / 17. - 0.3)
            .collect();
        let layer = Layer {
            weight,
            bias: vec![0.1, -0.2],
        };
        for dilation in [1, 2, 4, 9] {
            let got = layer.apply(&input, width, dilation).unwrap();
            for i in 0..frames {
                for c in 0..channels {
                    let mut sum = layer.bias[c];
                    for k in 0..3 {
                        let j = i as isize + (k as isize - 1) * dilation as isize;
                        if (0..frames as isize).contains(&j) {
                            for d in 0..width {
                                sum += input[j as usize * width + d]
                                    * layer.weight[(k * width + d) * channels + c];
                            }
                        }
                    }
                    let want = sum.max(0.);
                    assert!(
                        (got[i * channels + c] - want).abs() < 1e-6,
                        "{dilation} {i} {c}"
                    );
                }
            }
        }
        // The head is a per-frame affine map without ReLU.
        let head = Layer {
            weight: vec![-1., 0., 0., 1., 0., 0.],
            bias: vec![0., 0.5],
        };
        let out = head.apply(&input[..2 * width], width, 0).unwrap();
        assert_eq!(out, [-input[0], 0.5 + input[1], -input[3], 0.5 + input[4]]);
    }

    #[test]
    fn both_paths_link_repeats_to_original_partial_frames() {
        // Pass a central stroke straight through four convolution layers.
        let layers = (0..4)
            .map(|i| {
                let width = if i == 0 { 64 } else { 80 };
                let mut weight = vec![0.; 3 * width * 80];
                weight[(width + if i == 0 { 16 } else { 0 }) * 80] = 1.;
                (
                    Layer {
                        weight,
                        bias: vec![0.; 80],
                    },
                    1,
                )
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
