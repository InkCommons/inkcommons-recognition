//! Character and word error rates for the French and English protocol in
//! `docs/evaluation.md`. The standalone functions use strict scoring.

use unicode_normalization::UnicodeNormalization;
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Strict,
    Lenient,
    /// Strict, with decimal separators between digits folded to one symbol
    /// (`3,14`, `3.14` and `3{,}14` alike): see [`crate::decimals::fold_text`].
    Separator,
}

impl Variant {
    pub fn normalize(self, text: &str) -> String {
        let strict = normalize(text);
        match self {
            Self::Strict => return strict,
            Self::Separator => return crate::decimals::fold_text(&strict),
            Self::Lenient => {}
        }

        let mut folded = String::new();
        for c in strict.to_lowercase().nfd() {
            match c {
                'œ' => folded.push_str("oe"),
                'æ' => folded.push_str("ae"),
                // Keep contractions and elisions in one word.
                '\'' => {}
                _ => match c.general_category_group() {
                    GeneralCategoryGroup::Mark => {}
                    GeneralCategoryGroup::Punctuation => folded.push(' '),
                    _ => folded.push(c),
                },
            }
        }
        collapse_whitespace(&folded)
    }

    /// Return (character, word) tallies using the same normalised texts.
    pub fn score(self, reference: &str, hypothesis: &str) -> (Tally, Tally) {
        let r = self.normalize(reference);
        let h = self.normalize(hypothesis);
        (characters(&r, &h), words(&r, &h))
    }
}

fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub use inkcommons_recognizer::metrics::{edit_distance, normalize};

/// Errors and reference length accumulated over a test set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub errors: usize,
    pub reference: usize,
}

impl Tally {
    pub fn rate(&self) -> f64 {
        if self.reference == 0 {
            if self.errors == 0 {
                0.0
            } else {
                1.0
            }
        } else {
            self.errors as f64 / self.reference as f64
        }
    }

    pub fn add(&mut self, other: Tally) {
        self.errors += other.errors;
        self.reference += other.reference;
    }
}

pub fn cer(reference: &str, hypothesis: &str) -> Tally {
    characters(&normalize(reference), &normalize(hypothesis))
}

fn characters(reference: &str, hypothesis: &str) -> Tally {
    let r: Vec<char> = reference.chars().collect();
    let h: Vec<char> = hypothesis.chars().collect();
    Tally {
        errors: edit_distance(&r, &h),
        reference: r.len(),
    }
}

pub fn wer(reference: &str, hypothesis: &str) -> Tally {
    words(&normalize(reference), &normalize(hypothesis))
}

fn words(reference: &str, hypothesis: &str) -> Tally {
    let r: Vec<&str> = reference.split_whitespace().collect();
    let h: Vec<&str> = hypothesis.split_whitespace().collect();
    Tally {
        errors: edit_distance(&r, &h),
        reference: r.len(),
    }
}

/// Character classes for the M2.7 digits report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CharClass {
    Digit,
    Letter,
    Space,
    /// Punctuation, maths operators, currency and unit signs.
    Symbol,
}

impl CharClass {
    pub const ALL: [Self; 4] = [Self::Digit, Self::Letter, Self::Space, Self::Symbol];

    pub fn of(c: char) -> Self {
        if c.is_ascii_digit() {
            Self::Digit
        } else if c.is_alphabetic() {
            Self::Letter
        } else if c.is_whitespace() {
            Self::Space
        } else {
            Self::Symbol
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Digit => "digits",
            Self::Letter => "letters",
            Self::Space => "spaces",
            Self::Symbol => "symbols",
        }
    }
}

/// Strict character errors split by class, in [`CharClass::ALL`] order.
/// One minimum edit alignment charges a substitution or deletion to the
/// class of the reference scalar and an insertion to the class of the
/// inserted scalar. The errors sum to the strict CER numerator and the
/// reference lengths to its denominator.
pub fn class_errors(reference: &str, hypothesis: &str) -> [Tally; 4] {
    let r: Vec<char> = normalize(reference).chars().collect();
    let h: Vec<char> = normalize(hypothesis).chars().collect();
    let (n, m) = (r.len(), h.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = usize::from(r[i - 1] != h[j - 1]);
            d[i][j] = (d[i - 1][j - 1] + cost)
                .min(d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1);
        }
    }
    let mut tallies = [Tally::default(); 4];
    for &c in &r {
        tallies[CharClass::of(c) as usize].reference += 1;
    }
    // Trace back, preferring matches and substitutions, then deletions.
    let (mut i, mut j) = (n, m);
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && d[i][j] == d[i - 1][j - 1] + usize::from(r[i - 1] != h[j - 1]) {
            if r[i - 1] != h[j - 1] {
                tallies[CharClass::of(r[i - 1]) as usize].errors += 1;
            }
            (i, j) = (i - 1, j - 1);
        } else if i > 0 && d[i][j] == d[i - 1][j] + 1 {
            tallies[CharClass::of(r[i - 1]) as usize].errors += 1;
            i -= 1;
        } else {
            tallies[CharClass::of(h[j - 1]) as usize].errors += 1;
            j -= 1;
        }
    }
    tallies
}

/// Whether the hypothesis starts with the reference's first character, after
/// strict normalisation (M2.9 leading-character rate). An empty reference
/// has no first character and counts as kept.
pub fn first_kept(reference: &str, hypothesis: &str) -> bool {
    let (r, h) = (normalize(reference), normalize(hypothesis));
    match r.chars().next() {
        None => true,
        Some(c) => h.starts_with(c),
    }
}

#[cfg(test)]
mod class_tests {
    use super::*;

    #[test]
    fn first_kept_checks_the_leading_character_only() {
        assert!(first_kept("482", "481"));
        assert!(!first_kept("482", "82"));
        assert!(!first_kept("Île", "ile"));
        assert!(first_kept("Île", "I\u{302}le"));
        assert!(!first_kept("7", ""));
        assert!(first_kept("", "x"));
    }

    #[test]
    fn class_errors_sum_to_the_strict_cer() {
        for (r, h) in [
            ("1234567", "lsot"),
            ("8910", "flo"),
            ("3,5 cm", "3,5cm"),
            ("x+2=5", "xt2s"),
            ("", "12"),
            ("Le bus 42", "Le bus 42"),
        ] {
            let classes = class_errors(r, h);
            let total = cer(r, h);
            assert_eq!(
                classes.iter().map(|t| t.errors).sum::<usize>(),
                total.errors,
                "{r}"
            );
            assert_eq!(
                classes.iter().map(|t| t.reference).sum::<usize>(),
                total.reference
            );
        }
    }

    #[test]
    fn class_errors_charge_the_reference_class() {
        let [digits, letters, spaces, symbols] = class_errors("3,5 cm", "3,5cn");
        assert_eq!((digits.errors, digits.reference), (0, 2));
        assert_eq!((letters.errors, letters.reference), (1, 2));
        assert_eq!((spaces.errors, spaces.reference), (1, 1));
        assert_eq!((symbols.errors, symbols.reference), (0, 1));
        // An inserted letter in a number is charged to letters.
        let [digits, letters, ..] = class_errors("12", "1a2");
        assert_eq!(
            (digits.errors, letters.errors, letters.reference),
            (0, 1, 0)
        );
        assert_eq!(CharClass::of('€'), CharClass::Symbol);
        assert_eq!(CharClass::of('é'), CharClass::Letter);
        assert_eq!(CharClass::of('²'), CharClass::Symbol);
    }
}
