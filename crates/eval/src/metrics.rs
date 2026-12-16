//! Character and word error rates.
//!
//! Both texts are normalised the same way before comparison: Unicode NFC,
//! typographic apostrophes and quotes mapped to ASCII, and whitespace runs
//! collapsed. Case and accents are kept: in French, accents change meaning.
//! See `docs/evaluation.md`.

use unicode_normalization::UnicodeNormalization;

pub fn normalize(text: &str) -> String {
    let mapped: String = text
        .nfc()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{02BC}' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            '\u{00A0}' | '\u{202F}' | '\u{2009}' => ' ',
            c => c,
        })
        .collect();
    mapped.split_whitespace().collect::<Vec<_>>().join(" ")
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
    let r: Vec<char> = normalize(reference).chars().collect();
    let h: Vec<char> = normalize(hypothesis).chars().collect();
    Tally {
        errors: edit_distance(&r, &h),
        reference: r.len(),
    }
}

pub fn wer(reference: &str, hypothesis: &str) -> Tally {
    let r = normalize(reference);
    let h = normalize(hypothesis);
    let r: Vec<&str> = r.split(' ').filter(|w| !w.is_empty()).collect();
    let h: Vec<&str> = h.split(' ').filter(|w| !w.is_empty()).collect();
    Tally {
        errors: edit_distance(&r, &h),
        reference: r.len(),
    }
}
