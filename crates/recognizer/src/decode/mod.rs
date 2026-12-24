//! CTC decoding of a complete line. See docs/architecture.md for sidecar
//! formats, search semantics and the interpretation of confidence.

mod align;
mod beam;
mod language;
mod output;
mod path;

pub use align::{AlignmentConfidence, ForcedAlignment};
pub use beam::{BeamOptions, LanguageTerms, ScoreParts, SymbolLm, NUMERIC_LOG_PROB};
pub use language::{LanguageModel, Lexicon};
pub use output::OutputType;
use std::collections::BTreeMap;
use std::slice::ChunksExact;

use crate::{Candidate, Ink, Model, Recognition, RESULT_VERSION};

/// One class per Unicode scalar, plus a single CTC blank at any index.
#[derive(Clone, Debug)]
pub struct Alphabet {
    classes: Vec<Option<char>>,
    indices: BTreeMap<char, usize>,
    blank: usize,
}

impl Alphabet {
    /// Load UTF-8 lines in encoder order. Each line is a single scalar
    /// (including a literal space) or the marker `<blank>`.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, &'static str> {
        let mut classes = Vec::new();
        let mut indices = BTreeMap::new();
        let mut blank = None;
        for line in std::str::from_utf8(bytes)
            .map_err(|_| "invalid alphabet UTF-8")?
            .lines()
        {
            if line == "<blank>" {
                if blank.replace(classes.len()).is_some() {
                    return Err("duplicate blank");
                }
                classes.push(None);
            } else {
                let mut chars = line.chars();
                let c = chars.next().ok_or("empty alphabet entry")?;
                if chars.next().is_some() || c == '\r' {
                    return Err("expected one scalar per class");
                }
                if indices.insert(c, classes.len()).is_some() {
                    return Err("duplicate alphabet entry");
                }
                classes.push(Some(c));
            }
        }
        Ok(Self {
            classes,
            indices,
            blank: blank.ok_or("missing blank")?,
        })
    }

    pub fn blank(&self) -> usize {
        self.blank
    }

    /// Encoder columns, with `None` at the blank index.
    pub fn classes(&self) -> &[Option<char>] {
        &self.classes
    }
}

/// The host supplies the chosen decoding language and model revision.
pub struct Decoder<'a> {
    pub alphabet: &'a Alphabet,
    pub language: &'a str,
    pub model: &'a Model,
}

impl Decoder<'_> {
    /// Collapse the highest-scoring path. Ties favour the first column.
    /// Pass row-major natural log probabilities, one row per index map entry.
    pub fn greedy(
        &self,
        log_probs: &[f32],
        index_map: &[[u32; 2]],
        ink: &Ink,
    ) -> Result<Recognition, &'static str> {
        let rows = self.alphabet.rows(log_probs, index_map, ink)?;
        let path = greedy_path(rows);
        let candidate = self.alphabet.collapse(path, index_map, 1.0);
        let candidates = if candidate.text.is_empty() {
            vec![]
        } else {
            vec![candidate]
        };
        self.snapshot(candidates, ink)
    }

    /// Search distinct prefixes, then rescore survivors with the full CTC
    /// forward sum. Inputs have the same layout as for [Self::greedy].
    /// Classes outside `options.output_type` are masked first, and types
    /// without words ignore the lexicon and LM.
    pub fn beam_search(
        &self,
        log_probs: &[f32],
        index_map: &[[u32; 2]],
        ink: &Ink,
        options: BeamOptions<'_>,
    ) -> Result<Recognition, &'static str> {
        options.validate()?;
        let options = options.effective();
        if options.is_greedy() {
            // Validate the unmasked input so masking cannot hide bad scores.
            let _ = self.alphabet.rows(log_probs, index_map, ink)?;
            let masked = self.alphabet.mask(log_probs, options.output_type);
            return self.greedy(&masked, index_map, ink);
        }
        self.ranked(log_probs, index_map, ink, options, false)
    }

    pub(crate) fn ranked(
        &self,
        log_probs: &[f32],
        index_map: &[[u32; 2]],
        ink: &Ink,
        options: BeamOptions<'_>,
        dense_best: bool,
    ) -> Result<Recognition, &'static str> {
        let options = options.effective();
        let rows = self.alphabet.rows(log_probs, index_map, ink)?;
        let masked = self.alphabet.mask(log_probs, options.output_type);
        let rows = match &masked {
            std::borrow::Cow::Owned(scores) => scores.chunks_exact(self.alphabet.classes.len()),
            std::borrow::Cow::Borrowed(_) => rows,
        };
        let mut dense = dense_best.then_some(ink);
        let candidates = self
            .alphabet
            .search(rows, options, dense_best, |text, score, path| {
                if let Some(ink) = dense.take() {
                    let spans = self.alphabet.align_path(path, index_map, ink, &text)?.spans;
                    Ok(Candidate { text, score, spans })
                } else {
                    Ok(self
                        .alphabet
                        .collapse(path.iter().copied(), index_map, score))
                }
            })?;
        self.snapshot(candidates, ink)
    }

    fn snapshot(&self, candidates: Vec<Candidate>, ink: &Ink) -> Result<Recognition, &'static str> {
        let result = Recognition {
            version: RESULT_VERSION,
            partial: false,
            model: self.model.clone(),
            language: self.language.into(),
            candidates,
        };
        result.validate_for(ink)?;
        Ok(result)
    }
}

impl Alphabet {
    /// Forced CTC score: the natural log likelihood of exact text, summed
    /// over every alignment, from row-major natural log probabilities (one
    /// row per frame). Empty text scores the all-blank path. An impossible
    /// target, such as more labels than frames, scores negative infinity.
    /// Scalars absent from the alphabet are errors.
    pub fn ctc_score(&self, log_probs: &[f32], text: &str) -> Result<f64, &'static str> {
        let rows = self.frames(log_probs)?;
        if rows.len() == 0 {
            return Err("expected at least one frame");
        }
        self.trellis(rows, text, None)
    }

    // Shape and value checks shared with [Self::rows], without source indices.
    fn frames<'a>(&self, log_probs: &'a [f32]) -> Result<ChunksExact<'a, f32>, &'static str> {
        let columns = self.classes.len();
        if log_probs.len() % columns != 0 {
            return Err("expected full rows of log probabilities");
        }
        let rows = log_probs.chunks_exact(columns);
        for row in rows.clone() {
            if row.iter().any(|&v| v.is_nan() || v > 0.0) || !row.iter().any(|v| v.is_finite()) {
                return Err("expected non-positive log probabilities and a possible class");
            }
        }
        Ok(rows)
    }

    fn rows<'a>(
        &self,
        log_probs: &'a [f32],
        index_map: &[[u32; 2]],
        ink: &Ink,
    ) -> Result<std::slice::ChunksExact<'a, f32>, &'static str> {
        let columns = self.classes.len();
        if index_map.len() > u32::MAX as usize
            || index_map.len().checked_mul(columns) != Some(log_probs.len())
        {
            return Err("expected one full row of log probabilities per source index");
        }
        let rows = self.frames(log_probs)?;
        for &[stroke, point] in index_map {
            if point == u32::MAX
                || ink
                    .strokes
                    .get(stroke as usize)
                    .is_none_or(|s| point as usize >= s.points.len())
            {
                return Err("source index out of bounds");
            }
        }
        if index_map.windows(2).any(|w| w[0] > w[1]) {
            return Err("expected source indices in writing order");
        }
        Ok(rows)
    }
}

pub(crate) fn greedy_path(
    rows: std::slice::ChunksExact<'_, f32>,
) -> impl Iterator<Item = usize> + '_ {
    rows.map(|row| (1..row.len()).fold(0, |best, i| if row[i] > row[best] { i } else { best }))
}

pub(crate) fn log_softmax(scores: &mut [f32], classes: usize) {
    for row in scores.chunks_exact_mut(classes) {
        let max = row.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let log_sum = row.iter().map(|x| (x - max).exp()).sum::<f32>().ln();
        for x in row {
            *x = (*x - max) - log_sum;
        }
    }
}
