//! Scalar-indexed ranges on each side, in the original capture order.
use inkcommons_cursive::{layout_french_hand, FrenchHand, FrenchStyle, LayoutError};
use inkcommons_recognizer::{Ink, InkRange, Point, Span, SpanKind, Stroke};
use std::collections::BTreeSet;

#[derive(Clone)]
pub struct Alignment {
    pub ranges: Vec<Vec<InkRange>>,
    pub complete: BTreeSet<u32>,
}

impl Alignment {
    pub fn new(ink: &Ink, text: &str, spans: &[Span]) -> Result<Self, &'static str> {
        Span::validate_all(spans, text, Some(ink))?;
        let mut ranges = vec![vec![]; text.chars().count()];
        let mut budget = 1_000_000usize;
        for s in spans.iter().filter(|s| s.kind == SpanKind::Character) {
            for r in &s.ink {
                budget = budget
                    .checked_sub((r.end - r.start) as usize)
                    .ok_or("too many aligned samples")?;
                ranges[s.chars.start as usize].push(*r);
            }
        }
        for letter in &mut ranges {
            union(letter);
        }
        // Non-blank CTC runs often cover only the middle of a letter.
        // Count only character spans, never an overlapping word span.
        let mut all: Vec<_> = ranges.iter().flatten().copied().collect();
        union(&mut all);
        let complete = all
            .into_iter()
            .filter(|r| {
                r.start == 0 && r.end as usize == ink.strokes[r.stroke as usize].points.len()
            })
            .map(|r| r.stroke)
            .collect();
        Ok(Self { ranges, complete })
    }
}

// Order is unspecified in v1. Merge duplicates, overlaps and adjacent
// ranges only. A gap on one stroke gives no evidence of a pen lift.
fn union(ranges: &mut Vec<InkRange>) {
    ranges.sort_unstable_by_key(|r| (r.stroke, r.start));
    ranges.dedup_by(|next, prev| {
        if next.stroke == prev.stroke && next.start <= prev.end {
            prev.end = prev.end.max(next.end);
            true
        } else {
            false
        }
    });
}

pub struct Layout<'a> {
    pub text: &'a str,
    pub hand: FrenchHand,
    pub seed: u64,
    pub ink: Ink,
    pub ranges: Vec<Vec<InkRange>>,
}

pub fn layout(text: &str, hand: FrenchHand, seed: u64) -> Result<Layout<'_>, &'static str> {
    let points = layout_french_hand(text, seed, &hand.pen(), &FrenchStyle::default(), hand)
        .map_err(|e| match e {
            LayoutError::Empty => "expected a non-blank line",
            LayoutError::TooLong => "Cursive supports at most 128 scalars",
            LayoutError::UnsupportedCharacter(_) => "unsupported character in Cursive line",
            LayoutError::InvalidOptions => "invalid Cursive hand settings",
        })?;
    let mut model = Ink::default();
    let mut spans = vec![vec![]; text.chars().count()];
    for (stroke, path) in points.chunk_by(|_, q| q.pen_down != 0).enumerate() {
        let mut start = 0;
        for run in path.chunk_by(|p, q| p.letter == q.letter) {
            let end = start + run.len() as u32;
            spans[run[0].letter as usize].push(InkRange {
                stroke: stroke as u32,
                start,
                end,
            });
            start = end;
        }
        model.strokes.push(Stroke {
            points: path
                .iter()
                .map(|p| Point::new(p.x as f32, p.y as f32))
                .collect(),
        });
    }
    Ok(Layout {
        text,
        hand,
        seed,
        ink: model,
        ranges: spans,
    })
}
