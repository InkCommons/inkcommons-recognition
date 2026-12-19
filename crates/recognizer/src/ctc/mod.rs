//! One complete line, with no recurrent state shared across requests.
mod encoder;
pub(crate) use encoder::add_product;
mod incremental;
mod load;
mod writer;
pub use writer::{
    RebuildOptions, RebuildProgress, RebuildReport, WriterAdapter, WriterRebuild, WriterScore,
    WriterStep,
};

use crate::decode::{Alphabet, BeamOptions, Decoder, ForcedAlignment, OutputType};
use crate::marks::{delayed_marks, MarkOrder, StrokeOrder};
use crate::preprocess::{preprocess, FeatureConfig, Features};
use crate::{Error, Ink, Model, Options, Recognition, Recognizer, Span};
use encoder::Encoder;
pub use incremental::IncrementalRecognizer;
pub mod debug;

/// An owned BiLSTM-CTC model. See docs/spec/model-format.md for the two files.
#[derive(Clone)]
pub struct CtcRecognizer {
    // Only an unmodified reader can serve as the base of a writer adapter.
    base_hash: Option<[u8; 32]>,
    alphabet_hash: [u8; 32],
    encoder: Encoder,
    alphabet: Alphabet,
    config: FeatureConfig,
    model: Model,
    languages: Vec<String>,
}

impl CtcRecognizer {
    /// Validate and pack a v1 safetensors model and its exact alphabet bytes.
    pub fn from_bytes(weights: &[u8], alphabet: &[u8]) -> Result<Self, Error> {
        load::load(weights, alphabet).map_err(backend)
    }

    pub fn feature_config(&self) -> FeatureConfig {
        self.config
    }

    pub fn alphabet(&self) -> &Alphabet {
        &self.alphabet
    }

    /// Raw row-major projection, one row per v1 frame in alphabet order.
    pub fn logits(&self, rows: &[[f32; 3]]) -> Result<Vec<f32>, Error> {
        self.encoder.logits(rows).map_err(backend)
    }

    /// Natural log probabilities in the layout expected by [Decoder].
    pub fn log_probs(&self, rows: &[[f32; 3]]) -> Result<Vec<f32>, Error> {
        let mut scores = self.logits(rows)?;
        crate::decode::log_softmax(&mut scores, self.alphabet.classes().len());
        Ok(scores)
    }
}

fn backend(message: &str) -> Error {
    Error::Backend(message.into())
}

impl Recognizer for CtcRecognizer {
    fn languages(&self) -> &[String] {
        &self.languages
    }

    fn recognize(&self, ink: &Ink, options: &Options) -> Result<Recognition, Error> {
        self.recognize_with_beam(ink, options, BeamOptions::default())
    }
}

impl CtcRecognizer {
    /// Align exact text (e.g. a correction) without beam search. No language
    /// model or candidate score is needed. See [Alphabet::force_align].
    /// Uses the default [Options::mark_order].
    pub fn force_align(&self, ink: &Ink, text: &str) -> Result<ForcedAlignment, Error> {
        self.force_align_with(ink, text, Options::default().mark_order)
    }

    /// Like [Self::force_align] with an explicit delayed-mark setting.
    /// Spans refer to the original strokes and points either way.
    pub fn force_align_with(
        &self,
        ink: &Ink,
        text: &str,
        mark_order: MarkOrder,
    ) -> Result<ForcedAlignment, Error> {
        if ink.point_count() == 0 {
            return Err(Error::EmptyInk);
        }
        let line = Line::prepare(ink, self.config, mark_order)?;
        let mut aligned = self
            .alphabet
            .force_align(
                &self.log_probs(&line.features.rows)?,
                &line.features.index_map,
                line.ink(ink),
                text,
            )
            .map_err(backend)?;
        line.restore(&mut aligned.spans);
        Ok(aligned)
    }

    /// Like [Recognizer::recognize], with dense spans for the best reading
    /// only. Reuses the winning Viterbi path. Mapping T frames, L scalars
    /// and M strokes without letter emissions costs O(T + M L) extra time.
    pub fn recognize_dense(&self, ink: &Ink, options: &Options) -> Result<Recognition, Error> {
        let line = self.encode(ink, options)?;
        let beam = BeamOptions {
            max_candidates: options.max_candidates,
            output_type: options.output_type,
            ..Default::default()
        };
        let mut result = line
            .decoder()
            .ranked(
                &line.log_probs,
                &line.line.features.index_map,
                line.line.ink(ink),
                beam,
                true,
            )
            .map_err(backend)?;
        line.line.restore_all(&mut result);
        Ok(result)
    }

    /// Evaluate the best frame path with no language scoring or beam pruning.
    pub fn recognize_greedy(&self, ink: &Ink, options: &Options) -> Result<Recognition, Error> {
        self.encode(ink, options)?.greedy(ink)
    }

    /// Decode with custom search and language resources. The request's
    /// `options.max_candidates` and `options.output_type` take precedence
    /// over the same fields of `beam`.
    /// The per-frame natural log probabilities the decoder reads for `ink`
    /// (after delayed-mark reordering), for rescoring candidates found
    /// elsewhere with [crate::decode::Alphabet::ctc_score].
    pub fn line_log_probs(&self, ink: &Ink, options: &Options) -> Result<Vec<f32>, Error> {
        Ok(self.encode(ink, options)?.log_probs)
    }

    pub fn recognize_with_beam(
        &self,
        ink: &Ink,
        options: &Options,
        beam: BeamOptions<'_>,
    ) -> Result<Recognition, Error> {
        self.encode(ink, options)?.decode(ink, beam)
    }

    // The first supported request language, after checking for points.
    fn language(&self, ink: &Ink, options: &Options) -> Result<String, Error> {
        if ink.point_count() == 0 {
            return Err(Error::EmptyInk);
        }
        options
            .languages
            .iter()
            .find(|tag| self.languages.iter().any(|s| s.eq_ignore_ascii_case(tag)))
            .cloned()
            .ok_or(Error::UnsupportedLanguage)
    }

    fn encode(&self, ink: &Ink, options: &Options) -> Result<EncodedLine<'_>, Error> {
        let language = self.language(ink, options)?;
        let line = Line::prepare(ink, self.config, options.mark_order)?;
        Ok(EncodedLine {
            recognizer: self,
            language,
            log_probs: self.log_probs(&line.features.rows)?,
            line,
            max_candidates: options.max_candidates,
            output_type: options.output_type,
        })
    }
}

/// Features of one line, computed on a reordered copy when delayed marks
/// moved. Decoding reads that copy and results map back to the original.
struct Line {
    features: Features,
    reordered: Option<(Ink, StrokeOrder)>,
}

impl Line {
    fn prepare(ink: &Ink, config: FeatureConfig, mode: MarkOrder) -> Result<Self, Error> {
        Self::reorder(ink, config, delayed_marks(ink, mode))
    }

    fn reorder(ink: &Ink, config: FeatureConfig, order: StrokeOrder) -> Result<Self, Error> {
        let reordered = (!order.is_identity()).then(|| (order.apply(ink), order));
        let source = reordered.as_ref().map_or(ink, |(copy, _)| copy);
        let features = preprocess(source, config).map_err(|e| Error::Backend(e.to_string()))?;
        Ok(Self {
            features,
            reordered,
        })
    }

    /// The ink that frame source indices refer to.
    fn ink<'a>(&'a self, original: &'a Ink) -> &'a Ink {
        self.reordered.as_ref().map_or(original, |(copy, _)| copy)
    }

    fn restore(&self, spans: &mut [Span]) {
        if let Some((_, order)) = &self.reordered {
            for span in spans {
                order.restore_all(&mut span.ink);
            }
        }
    }

    fn restore_all(&self, result: &mut Recognition) {
        for candidate in &mut result.candidates {
            self.restore(&mut candidate.spans);
        }
    }
}

struct EncodedLine<'a> {
    recognizer: &'a CtcRecognizer,
    language: String,
    log_probs: Vec<f32>,
    line: Line,
    max_candidates: usize,
    output_type: OutputType,
}

impl EncodedLine<'_> {
    fn decoder(&self) -> Decoder<'_> {
        Decoder {
            alphabet: &self.recognizer.alphabet,
            model: &self.recognizer.model,
            language: &self.language,
        }
    }

    fn greedy(&self, ink: &Ink) -> Result<Recognition, Error> {
        self.decode(
            ink,
            BeamOptions {
                width: 1,
                ..Default::default()
            },
        )
    }

    fn decode(&self, ink: &Ink, mut beam: BeamOptions<'_>) -> Result<Recognition, Error> {
        beam.max_candidates = self.max_candidates;
        beam.output_type = self.output_type;
        let mut result = self
            .decoder()
            .beam_search(
                &self.log_probs,
                &self.line.features.index_map,
                self.line.ink(ink),
                beam,
            )
            .map_err(backend)?;
        self.line.restore_all(&mut result);
        Ok(result)
    }
}
