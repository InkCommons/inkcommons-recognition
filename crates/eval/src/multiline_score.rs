//! Scores of multi-line readings (M5.2c), for the multi-line capture prompts
//! (`docs/data/multiline-capture.md`): lines found against lines expected,
//! line-assignment accuracy (strokes put on the right line, when the truth
//! line of each stroke is known), CER per line and CER of the full text with
//! and without line breaks.
//!
//! Texts are compared after [`crate::metrics::normalize`], line by line, so
//! a line break stays one character in the CER with breaks. Without breaks,
//! every run of white space, line breaks included, counts as one space.

use crate::metrics::{edit_distance, normalize, Tally};

/// The score of one written prompt.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    /// Lines of the prompt, `None` for a free prompt (the writer chose).
    pub expected: Option<usize>,
    /// Lines the reader found.
    pub found: usize,
    /// One tally per expected line, after aligning the read lines with them
    /// (empty for a free prompt).
    pub lines: Vec<Tally>,
    /// The full text, a line break counting as one character.
    pub with_breaks: Tally,
    /// The full text, line breaks counting as spaces.
    pub without_breaks: Tally,
}

fn split_lines(text: &str) -> Vec<String> {
    text.split('\n')
        .map(normalize)
        .filter(|l| !l.is_empty())
        .collect()
}

fn chars(text: &str) -> Vec<char> {
    text.chars().collect()
}

/// Score a reading (lines joined by `\n`) against a truth. A free prompt
/// has no expected line count and no per-line scores: only the text without
/// breaks is compared with its truth, and `with_breaks` equals it.
pub fn score(truth: &str, free: bool, reading: &str) -> Sample {
    let read = split_lines(reading);
    let flat = |lines: &[String]| chars(&lines.join(" "));
    if free {
        let t = chars(&normalize(truth));
        let tally = Tally {
            errors: edit_distance(&t, &flat(&read)),
            reference: t.len(),
        };
        return Sample {
            expected: None,
            found: read.len(),
            lines: vec![],
            with_breaks: tally,
            without_breaks: tally,
        };
    }
    let expected = split_lines(truth);
    let broken = |lines: &[String]| chars(&lines.join("\n"));
    let (t, r) = (broken(&expected), broken(&read));
    let (tf, rf) = (flat(&expected), flat(&read));
    Sample {
        expected: Some(expected.len()),
        found: read.len(),
        lines: align(&expected, &read),
        with_breaks: Tally {
            errors: edit_distance(&t, &r),
            reference: t.len(),
        },
        without_breaks: Tally {
            errors: edit_distance(&tf, &rf),
            reference: tf.len(),
        },
    }
}

/// Pair read lines with expected lines, in order, at the least total cost:
/// a pair costs the edit distance of its two lines, an expected line left
/// alone costs its length (all missed), a read line left alone its length
/// (all extra, charged to the nearest expected line before it, or the first).
/// Returns one tally per expected line.
pub fn align(expected: &[String], read: &[String]) -> Vec<Tally> {
    let e: Vec<Vec<char>> = expected.iter().map(|l| chars(l)).collect();
    let r: Vec<Vec<char>> = read.iter().map(|l| chars(l)).collect();
    let (n, m) = (e.len(), r.len());
    // cost[i][j]: best cost of the first i expected and j read lines.
    let mut cost = vec![vec![usize::MAX; m + 1]; n + 1];
    let mut step = vec![vec![0u8; m + 1]; n + 1];
    cost[0][0] = 0;
    for i in 0..=n {
        for j in 0..=m {
            let here = cost[i][j];
            if here == usize::MAX {
                continue;
            }
            let mut relax = |a: usize, b: usize, c: usize, s: u8| {
                if here + c < cost[a][b] {
                    cost[a][b] = here + c;
                    step[a][b] = s;
                }
            };
            if i < n && j < m {
                relax(i + 1, j + 1, edit_distance(&e[i], &r[j]), 1);
            }
            if i < n {
                relax(i + 1, j, e[i].len(), 2);
            }
            if j < m {
                relax(i, j + 1, r[j].len(), 3);
            }
        }
    }
    let mut tallies: Vec<Tally> = e
        .iter()
        .map(|l| Tally {
            errors: 0,
            reference: l.len(),
        })
        .collect();
    let (mut i, mut j) = (n, m);
    while i > 0 || j > 0 {
        match step[i][j] {
            1 => {
                tallies[i - 1].errors += edit_distance(&e[i - 1], &r[j - 1]);
                i -= 1;
                j -= 1;
            }
            2 => {
                tallies[i - 1].errors += e[i - 1].len();
                i -= 1;
            }
            _ => {
                if let Some(t) = tallies.get_mut(i.saturating_sub(1)) {
                    t.errors += r[j - 1].len();
                }
                j -= 1;
            }
        }
    }
    tallies
}

/// Strokes put on the right line: each found line is matched to at most one
/// truth line, greedily by the number of strokes they share (most first);
/// a stroke counts as right when its found line is matched to its truth
/// line. A truth line split in two leaves the smaller part wrong, two lines
/// merged leave the smaller line wrong. Returns (right, strokes).
pub fn assignment(truth: &[usize], found: &[Vec<u32>]) -> (usize, usize) {
    let lines = truth.iter().copied().max().map_or(0, |m| m + 1);
    let mut shared = vec![vec![0usize; lines]; found.len()];
    for (f, strokes) in found.iter().enumerate() {
        for &s in strokes {
            if let Some(&t) = truth.get(s as usize) {
                shared[f][t] += 1;
            }
        }
    }
    let mut pairs: Vec<(usize, usize, usize)> = Vec::new();
    for (f, row) in shared.iter().enumerate() {
        for (t, &n) in row.iter().enumerate() {
            if n > 0 {
                pairs.push((n, f, t));
            }
        }
    }
    pairs.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let (mut used_f, mut used_t) = (vec![false; found.len()], vec![false; lines]);
    let mut right = 0;
    for (n, f, t) in pairs {
        if !used_f[f] && !used_t[t] {
            used_f[f] = true;
            used_t[t] = true;
            right += n;
        }
    }
    (right, truth.len())
}

/// Totals over written prompts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub samples: usize,
    /// Prompts with a known line count, and those where it was found.
    pub counted: usize,
    pub count_exact: usize,
    pub lines_expected: usize,
    pub lines_found: usize,
    pub lines: Tally,
    pub with_breaks: Tally,
    pub without_breaks: Tally,
    /// Strokes on the right line, over strokes with a truth line.
    pub assigned: (usize, usize),
}

impl Summary {
    pub fn add(&mut self, s: &Sample) {
        self.samples += 1;
        if let Some(n) = s.expected {
            self.counted += 1;
            self.count_exact += usize::from(n == s.found);
            self.lines_expected += n;
            self.lines_found += s.found;
        }
        for t in &s.lines {
            self.lines.add(*t);
        }
        self.with_breaks.add(s.with_breaks);
        self.without_breaks.add(s.without_breaks);
    }

    pub fn add_assignment(&mut self, (right, total): (usize, usize)) {
        self.assigned.0 += right;
        self.assigned.1 += total;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exact_reading_has_no_errors() {
        let s = score(
            "Il neige.\nTout est blanc.",
            false,
            "Il neige.\nTout est blanc.",
        );
        assert_eq!((s.expected, s.found), (Some(2), 2));
        assert!(s.lines.iter().all(|t| t.errors == 0));
        assert_eq!(
            s.with_breaks,
            Tally {
                errors: 0,
                reference: 25
            }
        );
        assert_eq!(s.without_breaks.errors, 0);
    }

    #[test]
    fn lines_read_as_one_cost_a_break_only_with_breaks() {
        let s = score(
            "Il neige.\nTout est blanc.",
            false,
            "Il neige. Tout est blanc.",
        );
        assert_eq!(s.found, 1);
        assert_eq!(s.with_breaks.errors, 1, "the break read as a space");
        assert_eq!(s.without_breaks.errors, 0);
        // The single read line pairs with one expected line; the other is missed.
        // Best: line 1 missed (9), line 2 against the whole reading (10).
        assert_eq!(
            s.lines.iter().map(|t| t.errors).collect::<Vec<_>>(),
            [9, 10]
        );
    }

    #[test]
    fn a_line_split_in_two_is_aligned_to_its_neighbours() {
        let s = score("abc\ndefgh\nij", false, "abc\ndef\ngh\nij");
        assert_eq!(s.found, 4);
        assert_eq!(s.lines[0].errors, 0);
        assert_eq!(s.lines[2].errors, 0);
        assert!(s.lines[1].errors >= 2);
        let missing = score("abc\ndefgh\nij", false, "abc\nij");
        assert_eq!(
            missing.lines.iter().map(|t| t.errors).collect::<Vec<_>>(),
            [0, 5, 0]
        );
    }

    #[test]
    fn free_prompts_ignore_breaks() {
        let s = score(
            "Le vent souffle sur la colline.",
            true,
            "Le vent souffle\nsur la colline.",
        );
        assert_eq!(s.expected, None);
        assert_eq!(s.found, 2);
        assert!(s.lines.is_empty());
        assert_eq!(s.without_breaks.errors, 0);
        assert_eq!(s.with_breaks, s.without_breaks);
    }

    #[test]
    fn assignment_matches_lines_one_to_one() {
        let truth = [0, 0, 0, 1, 1, 2, 2, 2];
        assert_eq!(
            assignment(&truth, &[vec![0, 1, 2], vec![3, 4], vec![5, 6, 7]]),
            (8, 8)
        );
        // A late dot on the wrong line.
        assert_eq!(
            assignment(&truth, &[vec![0, 1], vec![2, 3, 4], vec![5, 6, 7]]),
            (7, 8)
        );
        // Lines 1 and 2 merged: the smaller part is wrong.
        assert_eq!(
            assignment(&truth, &[vec![0, 1, 2], vec![3, 4, 5, 6, 7]]),
            (6, 8)
        );
        // Line 0 split: the smaller part is wrong.
        assert_eq!(
            assignment(&truth, &[vec![0, 1], vec![2], vec![3, 4], vec![5, 6, 7]]),
            (7, 8)
        );
    }

    #[test]
    fn the_summary_counts_exact_line_counts() {
        let mut sum = Summary::default();
        sum.add(&score("a\nb", false, "a\nb"));
        sum.add(&score("a\nb\nc", false, "a b\nc"));
        sum.add(&score("free text", true, "free\ntext"));
        assert_eq!((sum.samples, sum.counted, sum.count_exact), (3, 2, 1));
        assert_eq!((sum.lines_expected, sum.lines_found), (5, 4));
    }
}
