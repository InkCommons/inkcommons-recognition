use super::output::is_numeric_class;
use super::{align, path::log_add, Alphabet, LanguageModel, Lexicon, OutputType};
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
    /// Classes the search may emit. Types without words ignore the lexicon
    /// and LM. See [OutputType].
    pub output_type: OutputType,
    /// LM log probability of one numeric-class scalar, before `lm_weight`.
    /// Must be finite and at most zero. See [NUMERIC_LOG_PROB].
    pub numeric_log_prob: f64,
    /// Score digits and operators as one class (ADR 0026). When false, the
    /// LM scores every scalar with its own n-grams.
    pub numeric_class: bool,
    /// Character LM for output types without words (`number`,
    /// `alphanumeric`, `inline-math`). Ignored by `auto` and `text`. See
    /// ADR 0030.
    pub symbol_lm: Option<SymbolLm<'a>>,
}

/// A character LM and its weights for output types without words. A maths
/// LM trained on numeric and mixed text scores digits and operators with its
/// own n-grams (`numeric_class: false`). See ADR 0030.
#[derive(Clone, Copy, Debug)]
pub struct SymbolLm<'a> {
    pub lm: &'a LanguageModel,
    /// Maximum suffix length in Unicode scalars. Must be positive.
    pub order: usize,
    pub weight: f32,
    pub word_bonus: f32,
    pub char_bonus: f32,
    /// Score digits and operators as one class, as `auto` does with a prose LM.
    pub numeric_class: bool,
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
            output_type: OutputType::Auto,
            numeric_log_prob: NUMERIC_LOG_PROB,
            numeric_class: true,
            symbol_lm: None,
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
            || !self.numeric_log_prob.is_finite()
            || self.numeric_log_prob > 0.0
            || self
                .unknown_word_penalty
                .is_some_and(|p| !p.is_finite() || p < 0.0)
            || self.symbol_lm.is_some_and(|s| {
                s.order == 0
                    || !s.weight.is_finite()
                    || s.weight < 0.0
                    || !s.word_bonus.is_finite()
                    || !s.char_bonus.is_finite()
            })
        {
            return Err("invalid beam width or language scoring parameter");
        }
        Ok(())
    }

    /// Types without words drop the lexicon and the prose LM, and use the
    /// symbol LM with its own weights if one is given.
    pub(crate) fn effective(self) -> Self {
        if self.output_type.uses_words() {
            return self;
        }
        match self.symbol_lm {
            Some(s) => Self {
                lexicon: None,
                lm: Some(s.lm),
                lm_order: s.order,
                lm_weight: s.weight,
                word_bonus: s.word_bonus,
                char_bonus: s.char_bonus,
                numeric_class: s.numeric_class,
                ..self
            },
            None => Self {
                lexicon: None,
                lm: None,
                ..self
            },
        }
    }

    /// The numeric class log probability, or None when the LM scores every scalar.
    fn numeric(&self) -> Option<f64> {
        self.numeric_class.then_some(self.numeric_log_prob)
    }

    /// The language terms that the beam adds to a complete text: weighted
    /// character LM log probabilities (with the numeric class scoring of
    /// ADR 0026), word and character bonuses. Use it with
    /// [Alphabet::ctc_score] to rescore candidates found elsewhere. Output
    /// types without words use the symbol LM or none, as in the beam.
    /// Lexicon constraints are not supported here.
    pub fn language_score(&self, text: &str) -> Result<f64, &'static str> {
        let options = self.effective();
        if options.lexicon.is_some() {
            return Err("language score without a lexicon only");
        }
        let terms =
            LanguageTerms::with_numeric(text, options.lm, options.lm_order, options.numeric());
        Ok(terms.combine(options.lm_weight, options.word_bonus, options.char_bonus))
    }

    /// The weighted terms the beam adds to a complete text, one by one.
    /// Their sum equals [Self::language_score] up to rounding, plus the
    /// unknown word penalties of a lexicon. Output types without words drop
    /// the lexicon and use the symbol LM or none, as in the beam. For
    /// diagnostics (ADR 0029).
    pub fn score_parts(&self, text: &str) -> ScoreParts {
        let options = self.effective();
        let mut parts = ScoreParts::default();
        let weight = f64::from(options.lm_weight);
        let mut previous: Option<char> = None;
        let mut node = Some(0);
        let penalty = -f64::from(options.unknown_word_penalty.unwrap_or(0.0));
        for (i, c) in text.char_indices() {
            if !c.is_whitespace() && previous.is_none_or(char::is_whitespace) {
                parts.words += 1;
                parts.word_bonus += f64::from(options.word_bonus);
            }
            parts.chars += 1;
            parts.char_bonus += f64::from(options.char_bonus);
            if let Some(lexicon) = options.lexicon {
                if c.is_whitespace() {
                    if node.is_some_and(|n| n != 0 && !lexicon.complete(n)) {
                        parts.lexicon += penalty;
                    }
                    node = Some(0);
                } else if let Some(n) = node {
                    node = lexicon.step(n, c);
                    if node.is_none() {
                        parts.lexicon += penalty;
                    }
                }
            }
            if let Some(lm) = options.lm {
                let prefix = &text[..i + c.len_utf8()];
                let score = language_score(lm, prefix, c, options.lm_order, options.numeric());
                if options.numeric_class && class_scored(c, previous) {
                    parts.numeric_chars += 1;
                    parts.numeric += weight * score;
                } else {
                    parts.lm += weight * score;
                }
            }
            previous = Some(c);
        }
        if options
            .lexicon
            .is_some_and(|lexicon| node.is_some_and(|n| n != 0 && !lexicon.complete(n)))
        {
            parts.lexicon += penalty;
        }
        parts
    }

    pub(crate) fn is_greedy(&self) -> bool {
        self.width == 1
            && self.max_candidates > 0
            && self.lexicon.is_none()
            && (self.lm.is_none() || self.lm_weight == 0.0)
            && self.word_bonus == 0.0
            && self.char_bonus == 0.0
    }
}

/// Weighted language terms of one text, in natural log units, from
/// [BeamOptions::score_parts]. A candidate's beam score is its CTC log
/// likelihood plus `lm + numeric + word_bonus + char_bonus + lexicon`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct ScoreParts {
    /// Weighted character LM log probabilities, except numeric-class scalars.
    pub lm: f64,
    /// Weighted constant score of numeric-class scalars (ADR 0026 §3).
    pub numeric: f64,
    pub word_bonus: f64,
    pub char_bonus: f64,
    /// Unknown word penalties of a lexicon, zero or negative.
    pub lexicon: f64,
    /// Non-whitespace runs.
    pub words: u32,
    /// Unicode scalars, including whitespace.
    pub chars: u32,
    /// Scalars scored as the numeric class.
    pub numeric_chars: u32,
}

impl ScoreParts {
    pub fn total(&self) -> f64 {
        self.lm + self.numeric + self.word_bonus + self.char_bonus + self.lexicon
    }
}

/// Unweighted language components of a complete text, so that weights can
/// be changed without recomputing the LM.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LanguageTerms {
    /// Sum of character LM natural log probabilities, zero without a model.
    pub lm: f64,
    /// Non-whitespace runs.
    pub words: u32,
    /// Unicode scalars, including whitespace.
    pub chars: u32,
}

impl LanguageTerms {
    /// Score each scalar given its prefix, as the beam does, including the
    /// numeric class scoring of ADR 0026.
    pub fn of(text: &str, lm: Option<&LanguageModel>, order: usize) -> Self {
        Self::with_numeric(text, lm, order, Some(NUMERIC_LOG_PROB))
    }

    /// As [LanguageTerms::of], with another numeric class log probability,
    /// or None to let the LM score every scalar with its own n-grams.
    pub fn with_numeric(
        text: &str,
        lm: Option<&LanguageModel>,
        order: usize,
        numeric: Option<f64>,
    ) -> Self {
        let mut terms = Self::default();
        let mut previous: Option<char> = None;
        for (i, c) in text.char_indices() {
            if !c.is_whitespace() && previous.is_none_or(char::is_whitespace) {
                terms.words += 1;
            }
            terms.chars += 1;
            if let Some(lm) = lm {
                terms.lm += language_score(lm, &text[..i + c.len_utf8()], c, order, numeric);
            }
            previous = Some(c);
        }
        terms
    }

    /// Weighted sum. Equal to the beam's running total up to rounding.
    pub fn combine(self, lm_weight: f32, word_bonus: f32, char_bonus: f32) -> f64 {
        f64::from(lm_weight) * self.lm
            + f64::from(word_bonus) * f64::from(self.words)
            + f64::from(char_bonus) * f64::from(self.chars)
    }
}

const ZERO: f64 = f64::NEG_INFINITY;

/// Default LM log probability of one scalar of the numeric class (digits and
/// maths operators): a uniform choice among ten digits. Set
/// [BeamOptions::numeric_log_prob] to use another value. The prose LM does not score
/// these scalars, and later scalars do not see them as context. A digit right
/// after a letter is the exception: it stays inside the word and the LM
/// scores it as before, so look-alike digits (l and 1, o and 0) do not
/// break into words. See ADR 0026.
pub const NUMERIC_LOG_PROB: f64 = -std::f64::consts::LN_10;

fn class_scored(c: char, previous: Option<char>) -> bool {
    is_numeric_class(c) && !(c.is_ascii_digit() && previous.is_some_and(char::is_alphabetic))
}

/// Score the last scalar of `text`, which ends with `c`. Without a numeric
/// class score, the LM scores every scalar in its full context.
fn language_score(
    lm: &LanguageModel,
    text: &str,
    c: char,
    order: usize,
    numeric: Option<f64>,
) -> f64 {
    let Some(numeric) = numeric else {
        return lm.score(text, order);
    };
    let body = &text[..text.len() - c.len_utf8()];
    if class_scored(c, body.chars().next_back()) {
        return numeric;
    }
    // The context starts after the last class-scored scalar within reach.
    let start = body
        .char_indices()
        .rev()
        .take(order.saturating_sub(1))
        .find(|&(i, s)| class_scored(s, body[..i].chars().next_back()))
        .map_or(0, |(i, s)| i + s.len_utf8());
    lm.score(&text[start..], order)
}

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
            let score = language_score(lm, &extended, c, options.lm_order, options.numeric());
            self.language += f64::from(options.lm_weight) * score;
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

    // Pruning may have removed paths to a retained text. Restore those paths
    // with the full forward sum and re-rank the entire final beam, best first.
    // Each score is the CTC log likelihood plus the language terms.
    fn final_beam(
        &self,
        rows: ChunksExact<'_, f32>,
        options: BeamOptions<'_>,
    ) -> Result<Vec<(String, f64)>, &'static str> {
        if rows.len() == 0 {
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
        let mut ranked = Vec::new();
        for (text, prefix) in beam {
            let ctc = self.trellis(rows.clone(), &text, None)?;
            ranked.push((text, ctc + prefix.language));
        }
        ranked.sort_by(|(a, x), (b, y)| y.total_cmp(x).then_with(|| a.cmp(b)));
        Ok(ranked)
    }

    /// The final beam as non-empty texts with unnormalised log scores (CTC
    /// log likelihood plus [BeamOptions::language_score]), best first, at most
    /// `options.max_candidates`. Unlike [super::Decoder::beam_search] an empty
    /// best reading does not hide the others. Pass row-major natural log
    /// probabilities, one row per frame. As in [super::Decoder::beam_search], classes
    /// outside `options.output_type` are masked and types without words
    /// ignore the lexicon and LM.
    pub fn n_best(
        &self,
        log_probs: &[f32],
        options: BeamOptions<'_>,
    ) -> Result<Vec<(String, f64)>, &'static str> {
        options.validate()?;
        let options = options.effective();
        // Validate the unmasked input so masking cannot hide bad scores.
        let _ = self.frames(log_probs)?;
        let masked = self.mask(log_probs, options.output_type);
        let mut ranked = self.final_beam(self.frames(&masked)?, options)?;
        ranked.retain(|(text, _)| !text.is_empty());
        ranked.truncate(options.max_candidates);
        Ok(ranked)
    }

    pub(crate) fn search<T>(
        &self,
        rows: ChunksExact<'_, f32>,
        options: BeamOptions<'_>,
        dense_best: bool,
        mut candidate: impl FnMut(String, f64, &[usize]) -> Result<T, &'static str>,
    ) -> Result<Vec<T>, &'static str> {
        if options.max_candidates == 0 {
            return Ok(vec![]);
        }
        let mut ranked = self.final_beam(rows.clone(), options)?;
        if ranked.first().is_none_or(|(text, _)| text.is_empty()) {
            return Ok(vec![]);
        }
        let max = ranked[0].1;
        ranked.retain(|(text, _)| !text.is_empty());
        ranked.truncate(options.max_candidates);
        if dense_best {
            align::check_size(rows.len(), ranked[0].0.chars().count())?;
        }
        let norm: f64 = ranked.iter().map(|(_, score)| (score - max).exp()).sum();
        let mut path = vec![self.blank; rows.len()];
        ranked
            .into_iter()
            .map(|(text, score)| {
                let score = (score - max).exp() / norm;
                self.trellis(rows.clone(), &text, Some(&mut path))?;
                candidate(text, score, &path)
            })
            .collect()
    }
}
