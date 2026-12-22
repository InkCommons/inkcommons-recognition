//! Paired top readings. Keep totals only, never samples or writer identifiers.
use crate::metrics::cer;
use inkcommons_recognizer::{
    decode::{BeamOptions, LanguageModel, OutputType},
    Options,
};
use serde::Serialize;

/// The same French decoder settings for the single-file probe and synthetic sweep.
pub fn french_modes(lm: &LanguageModel) -> [(&'static str, Options, BeamOptions<'_>); 4] {
    [
        ("optical", OutputType::Auto, false, false),
        ("bonuses", OutputType::Auto, true, false),
        ("auto", OutputType::Auto, true, true),
        ("text", OutputType::Text, true, true),
    ]
    .map(|(name, output_type, bonuses, language)| {
        let options = Options {
            languages: vec!["fr".into()],
            output_type,
            max_candidates: 4,
            ..Default::default()
        };
        let beam = BeamOptions {
            width: 4,
            lm: language.then_some(lm),
            lm_order: 4,
            lm_weight: 0.35,
            word_bonus: if bonuses { 1.5 } else { 0.0 },
            char_bonus: if bonuses { 1.0 } else { 0.0 },
            ..Default::default()
        };
        (name, options, beam)
    })
}

#[derive(Default, Serialize)]
pub struct BowlComparison {
    samples: usize,
    characters: usize,
    edits_before: usize,
    edits_after: usize,
    exact_before: usize,
    exact_after: usize,
    changed: usize,
    fixed: usize,
    regressed: usize,
    contains_nine: usize,
    changed_with_nine: usize,
    gy_swaps_before: usize,
    gy_swaps_after: usize,
}

// Count only an unambiguous single substitution. Do not infer a letter
// alignment in the presence of insertions or several differences.
fn gy_swap(reference: &str, reading: &str) -> bool {
    if reference.chars().count() != reading.chars().count() {
        return false;
    }
    let mut diff = reference
        .chars()
        .zip(reading.chars())
        .filter(|(a, b)| a != b);
    matches!(diff.next(), Some(('g', 'y') | ('y', 'g'))) && diff.next().is_none()
}

impl BowlComparison {
    pub fn record(&mut self, truth: &str, before: &str, after: &str) {
        let a = cer(truth, before);
        let b = cer(truth, after);
        self.samples += 1;
        self.characters += a.reference;
        self.edits_before += a.errors;
        self.edits_after += b.errors;
        self.exact_before += usize::from(a.errors == 0);
        self.exact_after += usize::from(b.errors == 0);
        self.changed += usize::from(before != after);
        self.fixed += usize::from(a.errors != 0 && b.errors == 0);
        self.regressed += usize::from(a.errors == 0 && b.errors != 0);
        self.contains_nine += usize::from(truth.contains('9'));
        self.changed_with_nine += usize::from(truth.contains('9') && before != after);
        self.gy_swaps_before += usize::from(gy_swap(truth, before));
        self.gy_swaps_after += usize::from(gy_swap(truth, after));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_insertion_bonuses_language_and_output_type() {
        let lm = LanguageModel::from_bytes(b"inkcommons-char-lm-v1\t-10\n-1\tg\n").unwrap();
        let [optical, bonuses, auto, text] = french_modes(&lm);
        assert_eq!(
            [optical.0, bonuses.0, auto.0, text.0],
            ["optical", "bonuses", "auto", "text"]
        );
        assert_eq!(optical.1, bonuses.1);
        assert_eq!(bonuses.1, auto.1);
        assert_eq!(auto.1.output_type, OutputType::Auto);
        assert_eq!(text.1.output_type, OutputType::Text);
        assert!(optical.2.lm.is_none() && bonuses.2.lm.is_none());
        assert!(auto.2.lm.is_some() && text.2.lm.is_some());
        assert_eq!((optical.2.word_bonus, optical.2.char_bonus), (0., 0.));
        for (_, opts, beam) in [bonuses, auto, text] {
            assert_eq!((beam.word_bonus, beam.char_bonus), (1.5, 1.));
            assert_eq!((beam.width, opts.max_candidates), (4, 4));
        }
    }

    #[test]
    fn fixes_cannot_hide_regressions_or_changes_between_errors() {
        let mut stats = BowlComparison::default();
        stats.record("âge", "âye", "âge");
        stats.record("9", "9", "g");
        stats.record("y", "9", "g");
        stats.record("g", "", "");
        assert_eq!((stats.exact_before, stats.exact_after), (1, 1));
        assert_eq!((stats.edits_before, stats.edits_after), (3, 3));
        assert_eq!((stats.changed, stats.fixed, stats.regressed), (3, 1, 1));
        assert_eq!((stats.contains_nine, stats.changed_with_nine), (1, 1));
        assert_eq!((stats.gy_swaps_before, stats.gy_swaps_after), (1, 1));
        assert!(!gy_swap("gym", "yym!"));
        assert!(!gy_swap("gy", "yg"));
    }
}
