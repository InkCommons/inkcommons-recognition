//! Shared strict text scoring for local holdouts and inkrec.
use unicode_normalization::UnicodeNormalization;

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
