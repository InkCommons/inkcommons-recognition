//! Character and word error rates for the French and English protocol in
//! `docs/evaluation.md`. The standalone functions use strict scoring.

use unicode_normalization::UnicodeNormalization;
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Strict,
    Lenient,
}

impl Variant {
    pub fn normalize(self, text: &str) -> String {
        let strict = normalize(text);
        if self == Self::Strict {
            return strict;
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

/// Strict normalisation preserves case, accents, ligatures and punctuation.
pub fn normalize(text: &str) -> String {
    let mapped: String = text
        .nfc()
        .map(|c| match c {
            '‘' | '’' | 'ʼ' => '\'',
            '«' | '»' | '“' | '”' => '"',
            c => c,
        })
        .collect();
    collapse_whitespace(&mapped)
}

/// Levenshtein distance between two token sequences.
pub fn edit_distance<T: PartialEq>(a: &[T], b: &[T]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if x == y {
                diagonal
            } else {
                1 + diagonal.min(above).min(row[j])
            };
            diagonal = above;
        }
    }
    row[b.len()]
}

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
