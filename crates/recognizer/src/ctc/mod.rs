//! One complete line, with no recurrent state shared across requests.
mod encoder;
mod incremental;
mod load;
mod writer;
pub use writer::{
    RebuildOptions, RebuildProgress, RebuildReport, WriterAdapter, WriterRebuild, WriterScore,
    WriterStep,
};

use crate::decode::{Alphabet, BeamOptions, Decoder, ForcedAlignment};
use crate::preprocess::{preprocess, FeatureConfig};
use crate::{Error, Ink, Model, Options, Recognition, Recognizer};
use encoder::Encoder;
pub use incremental::IncrementalRecognizer;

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
        for row in scores.chunks_exact_mut(self.alphabet.classes().len()) {
            let max = row.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let log_sum = row.iter().map(|x| (x - max).exp()).sum::<f32>().ln();
            for x in row {
                *x = (*x - max) - log_sum;
            }
        }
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
    pub fn force_align(&self, ink: &Ink, text: &str) -> Result<ForcedAlignment, Error> {
        if ink.point_count() == 0 {
            return Err(Error::EmptyInk);
        }
        let line = preprocess(ink, self.config).map_err(|e| Error::Backend(e.to_string()))?;
        self.alphabet
            .force_align(&self.log_probs(&line.rows)?, &line.index_map, ink, text)
            .map_err(backend)
    }

    /// Like [Recognizer::recognize], with dense spans for the best reading
    /// only. Reuses the winning Viterbi path. Mapping T frames, L scalars
    /// and M strokes without letter emissions costs O(T + M L) extra time.
    pub fn recognize_dense(&self, ink: &Ink, options: &Options) -> Result<Recognition, Error> {
        let line = self.encode(ink, options)?;
        let beam = BeamOptions {
            max_candidates: options.max_candidates,
            ..Default::default()
        };
        line.decoder()
            .ranked(&line.log_probs, &line.index_map, ink, beam, true)
            .map_err(backend)
    }

    /// Evaluate the best frame path with no language scoring or beam pruning.
    pub fn recognize_greedy(&self, ink: &Ink, options: &Options) -> Result<Recognition, Error> {
        self.encode(ink, options)?.greedy(ink)
    }

    /// Decode with custom search and language resources. The request's
    /// `options.max_candidates` takes precedence over `beam.max_candidates`.
    pub fn recognize_with_beam(
        &self,
        ink: &Ink,
        options: &Options,
        beam: BeamOptions<'_>,
    ) -> Result<Recognition, Error> {
        self.encode(ink, options)?.decode(ink, beam)
    }

    fn encode(&self, ink: &Ink, options: &Options) -> Result<EncodedLine<'_>, Error> {
        if ink.point_count() == 0 {
            return Err(Error::EmptyInk);
        }
        let language = options
            .languages
            .iter()
            .find(|tag| self.languages.iter().any(|s| s.eq_ignore_ascii_case(tag)))
            .ok_or(Error::UnsupportedLanguage)?;
        let line = preprocess(ink, self.config).map_err(|e| Error::Backend(e.to_string()))?;
        Ok(EncodedLine {
            recognizer: self,
            language: language.clone(),
            log_probs: self.log_probs(&line.rows)?,
            index_map: line.index_map,
            max_candidates: options.max_candidates,
        })
    }
}

struct EncodedLine<'a> {
    recognizer: &'a CtcRecognizer,
    language: String,
    log_probs: Vec<f32>,
    index_map: Vec<[u32; 2]>,
    max_candidates: usize,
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
        self.decoder()
            .beam_search(&self.log_probs, &self.index_map, ink, beam)
            .map_err(backend)
    }
}
