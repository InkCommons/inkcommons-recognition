//! Evaluation helpers for delayed diacritic marks (M2.6).
//!
//! [`school_order`] rewrites labelled synthetic ink into school order, with
//! every separate mark written after the last body stroke of its word, and
//! [`letter_order`] writes each mark right after its letter instead.
//! [`MarkTally`] scores how often accented letters, dotted letters and t
//! survive recognition.

use crate::metrics::normalize;
use inkcommons_recognizer::marks::{Piece, StrokeOrder};
use inkcommons_recognizer::{Ink, Span};
use std::collections::BTreeMap;
use unicode_normalization::UnicodeNormalization;

/// Letters reported by `inkrec score-marks`. The first group carries a
/// French diacritic, then the letters with a dot or bar written separately.
pub const MARKED: &[char] = &[
    'é', 'è', 'ê', 'ë', 'à', 'â', 'ù', 'û', 'ü', 'ç', 'î', 'ï', 'ô', 'É', 'À', 'Ç', 'i', 'j', 't',
];

/// Also counted, for the capital and ligature rows of `inkrec score-marks`:
/// every uppercase letter and the ligatures œ and æ.
pub fn counted(c: char) -> bool {
    MARKED.contains(&c) || c.is_uppercase() || matches!(c, 'œ' | 'æ')
}

/// Characters a misread accent tends to become.
const APOSTROPHES: &[char] = &['\'', '’', '`', '´'];

/// Whether `c` has a combining diacritic after canonical decomposition.
pub fn accented(c: char) -> bool {
    c.nfd().count() > 1
}

fn base(c: char) -> char {
    c.nfd().next().unwrap_or(c)
}

/// Marks in labelled ink: a stroke that belongs to exactly one character
/// whose first ink range lies on an earlier stroke.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TruthMarks {
    /// First stroke of the owning character for each mark, else `None`.
    pub host: Vec<Option<u32>>,
    /// Word index of the first character on each stroke.
    pub word: Vec<usize>,
}

/// Returns `None` without truth spans or with spans outside the ink.
pub fn truth_marks(truth: &str, spans: &[Span], ink: &Ink) -> Option<TruthMarks> {
    if spans.is_empty() {
        return None;
    }
    let mut word = Vec::new();
    let mut current = 0usize;
    let mut in_word = false;
    for c in truth.chars() {
        if c.is_whitespace() {
            if in_word {
                current += 1;
            }
            in_word = false;
        } else {
            in_word = true;
        }
        word.push(current);
    }
    let n = ink.strokes.len();
    // Characters touching each stroke, with the first stroke of each character.
    let mut touching: Vec<Vec<(usize, u32)>> = vec![Vec::new(); n];
    for span in spans {
        let c = span.chars.start as usize;
        let first = span.ink.first()?.stroke;
        for range in &span.ink {
            let list = touching.get_mut(range.stroke as usize)?;
            if !list.iter().any(|&(d, _)| d == c) {
                list.push((c, first));
            }
        }
    }
    let mut out = TruthMarks {
        host: vec![None; n],
        word: vec![0; n],
    };
    let mut previous = 0usize;
    for (s, list) in touching.iter().enumerate() {
        if let [(_, first)] = list.as_slice() {
            if (*first as usize) < s {
                out.host[s] = Some(*first);
            }
        }
        out.word[s] = list
            .iter()
            .map(|&(c, _)| *word.get(c).unwrap_or(&previous))
            .min()
            .unwrap_or(previous);
        previous = out.word[s];
    }
    Some(out)
}

/// Order strokes as a school writer would: each word's bodies first, then
/// its marks in their original order (see [`truth_marks`]). Returns `None`
/// without truth spans.
pub fn school_order(truth: &str, spans: &[Span], ink: &Ink) -> Option<StrokeOrder> {
    let TruthMarks { host, word } = truth_marks(truth, spans, ink)?;
    let n = ink.strokes.len();
    let mark: Vec<bool> = host.iter().map(Option::is_some).collect();
    let mut last_body = BTreeMap::new();
    for s in (0..n).filter(|&s| !mark[s]) {
        last_body.insert(word[s], s);
    }
    let mut order = Vec::with_capacity(n);
    let mut placed = vec![false; n];
    for s in 0..n {
        if mark[s] {
            continue;
        }
        order.push(s as u32);
        placed[s] = true;
        for (&w, _) in last_body.iter().filter(|(_, &last)| last == s) {
            for m in (0..n).filter(|&m| mark[m] && word[m] == w) {
                order.push(m as u32);
                placed[m] = true;
            }
        }
    }
    // A word made only of marks keeps them in place at the end.
    order.extend((0..n).filter(|&m| !placed[m]).map(|m| m as u32));
    StrokeOrder::from_order(ink, &order)
}

/// Order strokes as a writer who traces each mark right after its letter:
/// the host body is cut just after the letter's last body point, the marks
/// of that letter follow, and the body resumes as a new stroke. Marks are
/// those of [`truth_marks`]. A mark that is already right after the end of
/// its letter's stroke stays in place. Returns `None` without truth spans.
pub fn letter_order(truth: &str, spans: &[Span], ink: &Ink) -> Option<StrokeOrder> {
    let TruthMarks { host, .. } = truth_marks(truth, spans, ink)?;
    let n = ink.strokes.len();
    let whole = |s: usize| Piece {
        stroke: s as u32,
        start: 0,
        end: ink.strokes[s].points.len() as u32,
    };
    // Insertion point of each mark: end of its letter's last body range.
    let mut at: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    let mut alone = vec![false; n];
    for m in (0..n).filter(|&m| host[m].is_some()) {
        let span = spans
            .iter()
            .find(|span| span.ink.iter().any(|r| r.stroke as usize == m))?;
        // Ignore the single joining point a span can share with the next stroke.
        let ranges: Vec<_> = span
            .ink
            .iter()
            .filter(|r| host.get(r.stroke as usize).is_some_and(Option::is_none))
            .collect();
        let body = ranges
            .iter()
            .rev()
            .find(|r| r.end > r.start + 1)
            .or(ranges.last());
        match body {
            Some(r) => at.entry((r.stroke, r.end)).or_default().push(m),
            None => alone[m] = true,
        }
    }
    let mut pieces = Vec::with_capacity(n + at.len());
    for s in 0..n {
        if host[s].is_some() {
            if alone[s] {
                pieces.push(whole(s));
            }
            continue;
        }
        let len = ink.strokes[s].points.len() as u32;
        let mut start = 0;
        for (&(_, end), marks) in at.range((s as u32, 0)..=(s as u32, u32::MAX)) {
            let end = end.min(len);
            if end > start {
                pieces.push(Piece {
                    stroke: s as u32,
                    start,
                    end,
                });
                start = end;
            }
            pieces.extend(marks.iter().map(|&m| whole(m)));
        }
        if start < len || len == 0 {
            pieces.push(Piece {
                stroke: s as u32,
                start,
                end: len,
            });
        }
    }
    StrokeOrder::from_pieces(ink, pieces)
}

/// Per-letter counts over aligned reference and hypothesis texts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Occurrences in the references.
    pub total: usize,
    /// Aligned to the identical letter.
    pub correct: usize,
    /// Aligned to the same letter without its diacritic, e.g. é read as e.
    pub stripped: usize,
    /// Read as an apostrophe, or as the base letter next to an apostrophe
    /// that the reference does not have there, e.g. é read as e'.
    pub apostrophe: usize,
}

impl Counts {
    pub fn add(&mut self, other: Counts) {
        self.total += other.total;
        self.correct += other.correct;
        self.stripped += other.stripped;
        self.apostrophe += other.apostrophe;
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MarkTally {
    pub letters: BTreeMap<char, Counts>,
}

impl MarkTally {
    /// Align strict-normalised texts by minimum character edits. Ties
    /// prefer a match or substitution, then a deletion.
    pub fn add(&mut self, reference: &str, hypothesis: &str) {
        let r: Vec<char> = normalize(reference).chars().collect();
        let h: Vec<char> = normalize(hypothesis).chars().collect();
        let w = h.len() + 1;
        let mut d = vec![0usize; (r.len() + 1) * w];
        for i in 0..=r.len() {
            for j in 0..=h.len() {
                d[i * w + j] = if i == 0 {
                    j
                } else if j == 0 {
                    i
                } else {
                    let cost = usize::from(r[i - 1] != h[j - 1]);
                    (d[(i - 1) * w + j - 1] + cost)
                        .min(d[(i - 1) * w + j] + 1)
                        .min(d[i * w + j - 1] + 1)
                };
            }
        }
        let (mut i, mut j) = (r.len(), h.len());
        while i > 0 {
            let here = d[i * w + j];
            let aligned =
                if j > 0 && here == d[(i - 1) * w + j - 1] + usize::from(r[i - 1] != h[j - 1]) {
                    j -= 1;
                    Some(h[j])
                } else if here == d[(i - 1) * w + j] + 1 {
                    None
                } else {
                    j -= 1;
                    continue;
                };
            i -= 1;
            let c = r[i];
            if counted(c) {
                let counts = self.letters.entry(c).or_default();
                counts.total += 1;
                counts.correct += usize::from(aligned == Some(c));
                counts.stripped +=
                    usize::from(accented(c) && aligned.is_some_and(|a| a != c && a == base(c)));
                let quote = |k: Option<usize>, other: Option<usize>| {
                    k.and_then(|k| h.get(k))
                        .is_some_and(|&q| APOSTROPHES.contains(&q))
                        && other
                            .and_then(|k| r.get(k))
                            .is_none_or(|&q| !APOSTROPHES.contains(&q))
                };
                counts.apostrophe += usize::from(
                    accented(c)
                        && match aligned {
                            Some(a) if APOSTROPHES.contains(&a) => true,
                            Some(a) if a == base(c) => {
                                quote(Some(j + 1), Some(i + 1))
                                    || quote(j.checked_sub(1), i.checked_sub(1))
                            }
                            _ => false,
                        },
                );
            }
        }
    }

    /// Sum of the accented letters in [`MARKED`].
    pub fn accented(&self) -> Counts {
        self.sum(|c| MARKED.contains(&c) && accented(c))
    }

    pub fn sum(&self, keep: impl Fn(char) -> bool) -> Counts {
        let mut out = Counts::default();
        for (&c, &counts) in &self.letters {
            if keep(c) {
                out.add(counts);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkcommons_recognizer::{InkRange, Point, SpanKind, Stroke};

    fn span(c: u32, ranges: &[(u32, u32, u32)]) -> Span {
        Span {
            kind: SpanKind::Character,
            chars: c..c + 1,
            ink: ranges
                .iter()
                .map(|&(stroke, start, end)| InkRange { stroke, start, end })
                .collect(),
        }
    }

    #[test]
    fn letter_order_cuts_the_body_after_the_marked_letter() {
        // « été » as one body (points 0–5 é, 5–10 t, 10–15 é) with the two
        // accents and the t bar written after the word.
        let stroke = |n: usize| Stroke {
            points: (0..n).map(|i| Point::new(i as f32, 0.0)).collect(),
        };
        let ink = Ink {
            strokes: vec![stroke(15), stroke(3), stroke(2), stroke(3)],
        };
        let spans = [
            span(0, &[(0, 0, 5), (1, 0, 3)]),
            span(1, &[(0, 5, 10), (2, 0, 2)]),
            span(2, &[(0, 10, 15), (3, 0, 3)]),
        ];
        let order = letter_order("été", &spans, &ink).unwrap();
        let pieces: Vec<_> = order
            .pieces()
            .iter()
            .map(|p| (p.stroke, p.start, p.end))
            .collect();
        assert_eq!(
            pieces,
            [
                (0, 0, 5),
                (1, 0, 3),
                (0, 5, 10),
                (2, 0, 2),
                (0, 10, 15),
                (3, 0, 3)
            ]
        );
        // School order keeps them after the word, as written here.
        assert!(school_order("été", &spans, &ink).unwrap().is_identity());
        // A single joining point on the next stroke does not move the cut.
        // « éa »: é ends stroke 0 and shares the first point of stroke 1.
        let joined = [
            span(0, &[(0, 0, 15), (1, 0, 1), (2, 0, 2)]),
            span(1, &[(1, 1, 4)]),
        ];
        let ink2 = Ink {
            strokes: vec![stroke(15), stroke(4), stroke(2)],
        };
        let order = letter_order("éa", &joined, &ink2).unwrap();
        assert_eq!(order.strokes(), [0, 2, 1]);
    }
}
