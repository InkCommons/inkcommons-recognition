//! Scalar-indexed ranges on each side, in the original capture order.
use crate::Settings;
use inkcommons_cursive::{
    layout_french_with_marks, FrenchHand, FrenchStyle, Gesture, LayoutError, PenPoint,
};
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
    pub settings: Settings,
    pub ink: Ink,
    pub ranges: Vec<Vec<InkRange>>,
    /// Model strokes that Cursive scheduled as marks (dots, bars, accents).
    pub marks: BTreeSet<u32>,
}

pub fn layout<'a>(
    text: &'a str,
    hand: FrenchHand,
    seed: u64,
    settings: &Settings,
) -> Result<Layout<'a>, &'static str> {
    let gesture = plan(text, hand, seed, settings)?;
    Ok(reference(text, hand, seed, settings, &gesture))
}

pub fn plan(
    text: &str,
    hand: FrenchHand,
    seed: u64,
    settings: &Settings,
) -> Result<Gesture, &'static str> {
    layout_french_with_marks(
        text,
        seed,
        &hand.pen(),
        &FrenchStyle::default(),
        hand,
        &settings.writer(),
        settings.schedule(hand),
    )
    .map(|mut gesture| {
        // After an immediate mark Cursive lands the pen back on the body
        // with a sample tagged by the marked letter, then continues into
        // the next letter. Give that landing to the letter it starts, so a
        // mark never leaves a one-sample stroke on its owner. Presets never
        // schedule immediate marks, so their output is unchanged. See
        // InkCommons/inkcommons-cursive#19.
        for stroke in gesture.points.chunk_by_mut(|_, q| q.pen_down != 0) {
            if let [first, second, ..] = stroke {
                if first.letter != second.letter {
                    first.letter = second.letter;
                }
            }
        }
        gesture
    })
    .map_err(|e| match e {
        LayoutError::Empty => "expected a non-blank line",
        LayoutError::TooLong => "Cursive supports at most 128 scalars",
        LayoutError::UnsupportedCharacter(_) => "unsupported character in Cursive line",
        LayoutError::InvalidOptions => "invalid Cursive hand settings",
    })
}

/// The comparison and replay use the same cuts, including inside joins.
pub fn runs(stroke: usize, path: &[PenPoint]) -> impl Iterator<Item = (InkRange, &[PenPoint])> {
    let mut start = 0;
    path.chunk_by(|p, q| p.letter == q.letter).map(move |run| {
        let end = start + run.len() as u32;
        let range = InkRange {
            stroke: stroke as u32,
            start,
            end,
        };
        start = end;
        (range, run)
    })
}

/// Take the gesture before placement. Placement moves points only.
pub fn reference<'a>(
    text: &'a str,
    hand: FrenchHand,
    seed: u64,
    settings: &Settings,
    gesture: &Gesture,
) -> Layout<'a> {
    let mut model = Ink::default();
    let mut spans = vec![vec![]; text.chars().count()];
    let mut marks = BTreeSet::new();
    let mut offset = 0;
    let points = &gesture.points;
    for (stroke, path) in points.chunk_by(|_, q| q.pen_down != 0).enumerate() {
        // A mark span starts at its own pen-up sample.
        if gesture.marks.iter().any(|m| m.range.start == offset) {
            marks.insert(stroke as u32);
        }
        offset += path.len();
        for (range, run) in runs(stroke, path) {
            spans[run[0].letter as usize].push(range);
        }
        model.strokes.push(Stroke {
            points: path
                .iter()
                .map(|p| Point::new(p.x as f32, p.y as f32))
                .collect(),
        });
    }
    Layout {
        text,
        hand,
        seed,
        settings: *settings,
        ink: model,
        ranges: spans,
        marks,
    }
}
