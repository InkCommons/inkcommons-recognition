use super::{align, path::log_add, Alphabet, LanguageModel, Lexicon};
use crate::{Candidate, Ink};
use std::collections::BTreeMap;
use std::slice::ChunksExact;

/// Search and language scoring parameters. No language constraints by default.
#[derive(Clone, Copy, Debug)]
pub struct BeamOptions<'a> {
    /// Maximum number of distinct prefixes after each frame. Must be positive.
    pub width: usize,
    pub max_candidates: usize,
    pub lexicon: Option<&'a Lexicon>,
    /// With a lexicon, allow unknown words at this non-negative log cost per word.
    /// By default every word must be in the lexicon.
    pub unknown_word_penalty: Option<f32>,
    pub lm: Option<&'a LanguageModel>,
    /// Maximum suffix length in Unicode scalars. Defaults to all available orders.
    pub lm_order: usize,
    pub lm_weight: f32,
    /// Added once at the start of each non-whitespace run.
    pub word_bonus: f32,
    /// Added once per collapsed Unicode scalar, including whitespace.
    pub char_bonus: f32,
}

impl Default for BeamOptions<'_> {
    fn default() -> Self {
        Self {
            width: 16,
            max_candidates: 5,
            lexicon: None,
            unknown_word_penalty: None,
            lm: None,
            lm_order: usize::MAX,
            lm_weight: 1.0,
            word_bonus: 0.0,
            char_bonus: 0.0,
        }
    }
}

impl BeamOptions<'_> {
    /// Check search parameters before starting a recognition session.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.width == 0
            || self.lm_order == 0
            || !self.word_bonus.is_finite()
            || !self.char_bonus.is_finite()
            || !self.lm_weight.is_finite()
            || self.lm_weight < 0.0
            || self
                .unknown_word_penalty
                .is_some_and(|p| !p.is_finite() || p < 0.0)
        {
            return Err("invalid beam width or language scoring parameter");
        }
        Ok(())
    }

    pub(super) fn is_greedy(&self) -> bool {
        self.width == 1
            && self.max_candidates > 0
            && self.lexicon.is_none()
            && (self.lm.is_none() || self.lm_weight == 0.0)
            && self.word_bonus == 0.0
            && self.char_bonus == 0.0
    }
}

const ZERO: f64 = f64::NEG_INFINITY;

// The language score depends only on the collapsed text. Keep it separate
// from the two acoustic sums so repeats and blanks never pay it twice.
#[derive(Clone, Copy)]
struct Prefix {
    blank: f64,
    label: f64,
    language: f64,
    // Root at a word boundary, None inside an escaped unknown word.
    node: Option<usize>,
}

impl Prefix {
    fn total(self) -> f64 {
        log_add(self.blank, self.label)
    }

    // An unfinished trie prefix is also an unknown word at a boundary.
    fn finish_word(&mut self, lexicon: &Lexicon, options: BeamOptions<'_>) -> Option<()> {
        if let Some(node) = self.node {
            if node == 0 {
                return None;
            }
            if !lexicon.complete(node) {
                self.language -= f64::from(options.unknown_word_penalty?);
            }
        }
        self.node = Some(0);
        Some(())
    }

    fn extend(mut self, text: &str, c: char, options: BeamOptions<'_>) -> Option<(String, Self)> {
        if let Some(lexicon) = options.lexicon {
            if c.is_whitespace() {
                self.finish_word(lexicon, options)?;
            } else if let Some(node) = self.node {
                self.node = lexicon.step(node, c);
                if self.node.is_none() {
                    self.language -= f64::from(options.unknown_word_penalty?);
                }
            }
        }
        if !c.is_whitespace() && text.chars().next_back().is_none_or(char::is_whitespace) {
            self.language += f64::from(options.word_bonus);
        }
        self.language += f64::from(options.char_bonus);
        let mut extended = String::with_capacity(text.len() + c.len_utf8());
        extended.push_str(text);
        extended.push(c);
        if let Some(lm) = options.lm {
            self.language += f64::from(options.lm_weight) * lm.score(&extended, options.lm_order);
        }
        self.blank = ZERO;
        self.label = ZERO;
        Some((extended, self))
    }
}

type Beam = Vec<(String, Prefix)>;

impl Alphabet {
    fn advance(&self, beam: Beam, row: &[f32], options: BeamOptions<'_>, last_frame: bool) -> Beam {
        let mut next = BTreeMap::new();
        for (text, prefix) in beam {
            let total = prefix.total();
            let last = text.chars().next_back();
            for (&class, &logp) in self.classes.iter().zip(row) {
                let Some(c) = class else { continue };
                // A second copy of the same scalar needs an intervening blank.
                let from = if Some(c) == last { prefix.blank } else { total };
                if from == ZERO || logp == f32::NEG_INFINITY {
                    continue;
                }
                if let Some((extended, child)) = prefix.extend(&text, c, options) {
                    let entry = next.entry(extended).or_insert(child);
                    entry.label = log_add(entry.label, from + f64::from(logp));
                }
            }

            // Blank and adjacent repeat both preserve the text. A shorter
            // prefix may already have contributed to this entry's label sum.
            let same = last.map_or(ZERO, |c| prefix.label + f64::from(row[self.indices[&c]]));
            let blank = total + f64::from(row[self.blank]);
            if blank != ZERO || same != ZERO {
                let entry = next.entry(text).or_insert(Prefix {
                    label: ZERO,
                    ..prefix
                });
                entry.blank = blank;
                entry.label = log_add(entry.label, same);
            }
        }

        // Complete words before the last cut so invalid endings take no slots.
        if let Some(lexicon) = options.lexicon.filter(|_| last_frame) {
            next.retain(|text, p| text.is_empty() || p.finish_word(lexicon, options).is_some());
        }
        let mut beam: Beam = next.into_iter().collect();
        if beam.len() > options.width {
            beam.select_nth_unstable_by(options.width, |(x, a), (y, b)| {
                (b.total() + b.language)
                    .total_cmp(&(a.total() + a.language))
                    .then_with(|| x.cmp(y))
            });
            beam.truncate(options.width);
        }
        beam
    }

    pub(super) fn search(
        &self,
        rows: ChunksExact<'_, f32>,
        index_map: &[[u32; 2]],
        options: BeamOptions<'_>,
        mut dense_best: Option<&Ink>,
    ) -> Result<Vec<Candidate>, &'static str> {
        if options.max_candidates == 0 || rows.len() == 0 {
            return Ok(vec![]);
        }
        let initial = Prefix {
            blank: 0.0,
            label: ZERO,
            language: 0.0,
            node: Some(0),
        };
        let mut beam = vec![(String::new(), initial)];
        for (t, row) in rows.clone().enumerate() {
            beam = self.advance(beam, row, options, t + 1 == rows.len());
            if beam.is_empty() {
                return Ok(vec![]);
            }
        }

        // Pruning may have removed paths to a retained text. Restore those
        // paths and re-rank the entire final beam before taking the top N.
        let mut ranked = Vec::new();
        for (text, prefix) in beam {
            let ctc = self.trellis(rows.clone(), &text, None)?;
            ranked.push((text, ctc + prefix.language));
        }
        ranked.sort_by(|(a, x), (b, y)| y.total_cmp(x).then_with(|| a.cmp(b)));
        if ranked[0].0.is_empty() {
            return Ok(vec![]);
        }
        let max = ranked[0].1;
        ranked.retain(|(text, _)| !text.is_empty());
        ranked.truncate(options.max_candidates);
        if dense_best.is_some() {
            align::check_size(rows.len(), ranked[0].0.chars().count())?;
        }
        let norm: f64 = ranked.iter().map(|(_, score)| (score - max).exp()).sum();
        let mut path = vec![self.blank; rows.len()];
        ranked
            .into_iter()
            .map(|(text, score)| {
                let score = (score - max).exp() / norm;
                self.trellis(rows.clone(), &text, Some(&mut path))?;
                if let Some(ink) = dense_best.take() {
                    let spans = self.align_path(&path, index_map, ink, &text)?.spans;
                    Ok(Candidate { text, score, spans })
                } else {
                    Ok(self.collapse(path.iter().copied(), index_map, score))
                }
            })
            .collect()
    }
}
