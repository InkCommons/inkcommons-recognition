//! One complete line, with no recurrent state shared across requests.
mod encoder;
mod load;

use crate::decode::{Alphabet, BeamOptions, Decoder};
use crate::preprocess::{preprocess, FeatureConfig};
use crate::{Error, Ink, Model, Options, Recognition, Recognizer};
use encoder::Encoder;

/// An owned BiLSTM-CTC model. See docs/spec/model-format.md for the two files.
pub struct CtcRecognizer {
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
        self.decode(ink, options, BeamOptions::default())
    }
}

impl CtcRecognizer {
    /// Evaluate the best frame path with no language scoring or beam pruning.
    pub fn recognize_greedy(&self, ink: &Ink, options: &Options) -> Result<Recognition, Error> {
        self.decode(
            ink,
            options,
            BeamOptions {
                width: 1,
                ..Default::default()
            },
        )
    }

    fn decode(
        &self,
        ink: &Ink,
        options: &Options,
        mut beam: BeamOptions<'_>,
    ) -> Result<Recognition, Error> {
        if ink.point_count() == 0 {
            return Err(Error::EmptyInk);
        }
        let language = options
            .languages
            .iter()
            .find(|tag| self.languages.iter().any(|s| s.eq_ignore_ascii_case(tag)))
            .ok_or(Error::UnsupportedLanguage)?;
        let line = preprocess(ink, self.config).map_err(|e| Error::Backend(e.to_string()))?;
        let decoder = Decoder {
            alphabet: &self.alphabet,
            model: &self.model,
            language,
        };
        beam.max_candidates = options.max_candidates;
        decoder
            .beam_search(&self.log_probs(&line.rows)?, &line.index_map, ink, beam)
            .map_err(backend)
    }
}
