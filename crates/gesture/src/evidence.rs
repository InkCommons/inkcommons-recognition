//! Evidence for comparing a transcript without trusted source ranges.
use crate::alignment::{Alignment, Layout};
use crate::Status;
use inkcommons_recognizer::page::{analyze_page, PageOptions};
use inkcommons_recognizer::preprocess::preprocess;
use inkcommons_recognizer::{CtcRecognizer, Ink, InkRange, Point};
use std::collections::BTreeMap;
use std::ops::Range;

pub struct Evidence {
    pub source: Alignment,
    pub control: Alignment,
    pub decisions: Vec<Status>,
    /// The letter that a line stroke count assigned an extra or missing stroke to.
    pub counted: Option<usize>,
    margins: Vec<Margin>,
}

struct Margin {
    left: (usize, usize),
    right: (usize, usize),
    earlier: u32,
    later: u32,
}

impl Evidence {
    /// Move all testable joins one resampled frame in the same direction.
    pub fn shifted(&self, later: bool) -> Option<Alignment> {
        let mut shifted = None;
        for m in &self.margins {
            let point = if later { m.later } else { m.earlier };
            let ((i, left), (j, right)) = (m.left, m.right);
            if point != self.source.ranges[i][left].end {
                let links = shifted.get_or_insert_with(|| self.source.clone());
                links.ranges[i][left].end = point;
                links.ranges[j][right].start = point;
            }
        }
        shifted
    }
}

pub fn check(
    ink: &Ink,
    recognizer: &CtcRecognizer,
    reference: &Layout<'_>,
    join_frames: usize,
    counts: bool,
) -> Result<Evidence, String> {
    let text = reference.text;
    if ink.point_count() == 0 {
        return Err(inkcommons_recognizer::Error::EmptyInk.to_string());
    }
    // Join checks map frames to the original writing order, so evidence
    // reads the ink as written (MarkOrder::Off, see docs/spec/delayed-marks.md).
    let line = preprocess(ink, recognizer.feature_config()).map_err(|e| e.to_string())?;
    let scores = recognizer
        .log_probs(&line.rows)
        .map_err(|e| e.to_string())?;
    let alphabet = recognizer.alphabet();
    let aligned = alphabet.force_align(&scores, &line.index_map, ink, text)?;
    let source = Alignment::new(ink, text, &aligned.spans)?;
    let mut decisions = vec![Status::Compared; aligned.frames.len()];

    // Forced paths exist even for unrelated ink. Require a majority against
    // all competing classes including blank. A single supplied scalar owns
    // the whole line regardless of when the encoder emits it.
    if decisions.len() > 1 {
        let classes = alphabet.classes();
        for (i, c) in text.chars().enumerate() {
            let col = classes
                .iter()
                .position(|&a| a == Some(c))
                .ok_or("missing class")?;
            if !aligned.frames[i]
                .clone()
                .any(|t| scores[t * classes.len() + col] > -std::f32::consts::LN_2)
            {
                decisions[i] = Status::WeakEmission;
            }
        }
    }

    let counted = check_marks(ink, &source.ranges, reference, &mut decisions, counts)?;
    let mut control = source.clone();
    // An extra lift inside a counted letter: project joins along both strokes.
    let lift = counted.and_then(|(_, lift)| lift);
    let counted = counted.map(|(index, _)| index);
    let margins = check_joins(
        ink,
        &line.index_map,
        &aligned.frames,
        &mut control,
        reference,
        &mut decisions,
        join_frames,
        lift,
    );
    Ok(Evidence {
        source,
        control,
        decisions,
        counted,
        margins,
    })
}

// M5.2 attaches a mark to a word. Merely landing in the same word is
// insufficient: the mark must be unresolved with attachment disabled.
fn check_marks(
    ink: &Ink,
    source: &[Vec<InkRange>],
    model: &Layout<'_>,
    decisions: &mut [Status],
    counts: bool,
) -> Result<Option<(usize, Option<u32>)>, String> {
    let reference = &model.ranges;
    if !source
        .iter()
        .chain(reference)
        .any(|ranges| ranges.len() > 1)
    {
        return Ok(None);
    }
    let located = if counts {
        locate_count_change(ink, source, model)
    } else {
        None
    };
    let page = |attach_marks| {
        analyze_page(
            ink,
            PageOptions {
                attach_marks,
                ruling: None,
            },
        )
        .map_err(|e| e.to_string())
    };
    let bare = page(false)?;
    let attached = page(true)?;
    let located = located.filter(|_| marks_near_owners(ink, source, &bare.unresolved));
    let mut owner = vec![None; ink.strokes.len()];
    for (id, word) in attached.lines.iter().flat_map(|l| &l.words).enumerate() {
        for &s in word {
            owner[s as usize] = Some(id);
        }
    }
    let isolated = source.len() == 1;
    let mut confirmed = None;
    for (index, ((parts, target), status)) in
        source.iter().zip(reference).zip(decisions).enumerate()
    {
        if *status != Status::Compared || (parts.len() == 1 && (isolated || target.len() <= 1)) {
            continue;
        }
        let word = owner[parts[0].stroke as usize];
        let marks = parts
            .iter()
            .filter(|r| bare.unresolved.binary_search(&r.stroke).is_ok())
            .count();
        // An isolated body split by a lift can have multiple body strokes
        // and no delayed marks. There is no competing letter to own them.
        let split = isolated && target.len() == 1 && marks == 0;
        // The line has one stroke more or less than the model and only this
        // letter differs. Page analysis must agree on the marks.
        let expected_marks = target
            .iter()
            .filter(|r| model.marks.contains(&r.stroke))
            .count();
        // One body and one mark fewer than the model, or the model's marks
        // and a body that continues across a lift.
        let bodies: Vec<InkRange> = parts
            .iter()
            .filter(|r| bare.unresolved.binary_search(&r.stroke).is_err())
            .copied()
            .collect();
        let lift = lift_between(ink, &bodies);
        let counted = located == Some(index)
            && if parts.len() < target.len() {
                marks + 1 == parts.len() && marks + 1 == expected_marks
            } else {
                marks == expected_marks && lift.is_some()
            };
        if bare.overflow
            || attached.overflow
            || word.is_none()
            || parts.iter().any(|r| owner[r.stroke as usize] != word)
            || (!split && !counted && (marks + 1 != parts.len() || parts.len() != target.len()))
        {
            *status = Status::UnconfirmedMark;
        } else if counted {
            confirmed = Some((index, lift.filter(|_| parts.len() > target.len())));
        }
    }
    Ok(confirmed)
}

/// The only letter whose stroke count differs from the model when the
/// whole line has exactly one stroke more or one stroke less than the model.
/// Letters without model ink do not count; a letter without links does.
fn locate_count_change(ink: &Ink, source: &[Vec<InkRange>], model: &Layout<'_>) -> Option<usize> {
    let strokes = |ink: &Ink| ink.strokes.iter().filter(|s| !s.points.is_empty()).count() as isize;
    let line = strokes(ink) - strokes(&model.ink);
    if line.abs() != 1 {
        return None;
    }
    let mut changed = source
        .iter()
        .zip(&model.ranges)
        .enumerate()
        .filter(|(_, (parts, target))| !target.is_empty() && parts.len() != target.len());
    let (index, (parts, target)) = changed.next()?;
    (changed.next().is_none() && parts.len() as isize - target.len() as isize == line)
        .then_some(index)
}

/// Every linked mark is horizontally nearest to the body of its own letter,
/// so a count change cannot be blamed on a mark given to a neighbour.
fn marks_near_owners(ink: &Ink, source: &[Vec<InkRange>], marks: &[u32]) -> bool {
    let is_mark = |r: &InkRange| marks.binary_search(&r.stroke).is_ok();
    let centre = |ranges: &mut dyn Iterator<Item = &InkRange>| {
        let (lo, hi) = ranges
            .flat_map(|r| &ink.strokes[r.stroke as usize].points[r.start as usize..r.end as usize])
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), p| {
                (a.min(p.x), b.max(p.x))
            });
        (lo <= hi).then_some((lo + hi) / 2.)
    };
    let bodies: Vec<Option<f32>> = source
        .iter()
        .map(|parts| centre(&mut parts.iter().filter(|r| !is_mark(r))))
        .collect();
    source.iter().enumerate().all(|(i, parts)| {
        parts.iter().filter(|r| is_mark(r)).all(|r| {
            let Some(x) = centre(&mut std::iter::once(r)) else {
                return true;
            };
            let nearest = bodies
                .iter()
                .enumerate()
                .filter_map(|(k, b)| b.map(|b| (k, (b - x).abs())))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            nearest.is_some_and(|(k, _)| k == i)
        })
    })
}

/// A stroke that some body part ends and whose next stroke the next body part
/// starts: the letter continues across a lift after it. Pass body parts only.
fn lift_between(ink: &Ink, parts: &[InkRange]) -> Option<u32> {
    parts
        .windows(2)
        .find(|w| {
            w[0].end as usize == ink.strokes[w[0].stroke as usize].points.len()
                && w[1].stroke == w[0].stroke + 1
                && w[1].start == 0
        })
        .map(|w| w[0].stroke)
}

// Index a shared stroke by the scalar and range owning each run. Ignore
// whitespace emissions: they can overlap letters and have no model body.
fn shared(
    parts: &[Vec<InkRange>],
    reference: &[Vec<InkRange>],
) -> BTreeMap<u32, Vec<(usize, usize)>> {
    let mut strokes = BTreeMap::<u32, Vec<_>>::new();
    for (i, ranges) in parts.iter().enumerate() {
        if !reference[i].is_empty() {
            for (k, r) in ranges.iter().enumerate() {
                strokes.entry(r.stroke).or_default().push((i, k));
            }
        }
    }
    strokes.retain(|_, owners| owners.len() > 1);
    for owners in strokes.values_mut() {
        owners.sort_by_key(|&(i, k)| parts[i][k].start);
    }
    strokes
}

#[allow(clippy::too_many_arguments)]
fn check_joins(
    ink: &Ink,
    map: &[[u32; 2]],
    frames: &[Range<usize>],
    alternate: &mut Alignment,
    model: &Layout<'_>,
    decisions: &mut [Status],
    join_frames: usize,
    lift: Option<u32>,
) -> Vec<Margin> {
    let mut margins = vec![];
    // A reference join proposes a second cut by fraction of travelled
    // distance. It can veto feedback but never replace a source link.
    let reference = &model.ranges;
    let mut expected = BTreeMap::new();
    for (s, owners) in shared(reference, reference) {
        let cuts = distances(&model.ink.strokes[s as usize].points);
        for pair in owners.windows(2) {
            let (i, left) = pair[0];
            let j = pair[1].0;
            let at = reference[i][left].end as usize;
            expected.insert((i, j), cuts[at] / cuts[cuts.len() - 1]);
        }
    }

    let mut uncertain = |i: usize, j: usize| {
        for k in [i, j] {
            if decisions[k] == Status::Compared {
                decisions[k] = Status::UncertainBoundary;
            }
        }
    };
    let ranges = &mut alternate.ranges;
    for (s, owners) in shared(ranges, reference) {
        // Across an extra lift the reference stroke continues on the other
        // stroke: measure the fraction along both, then keep this stroke's cuts.
        let points = &ink.strokes[s as usize].points;
        let (cuts, skip) = match lift {
            Some(a) if s == a || s == a + 1 => {
                let first = &ink.strokes[a as usize].points;
                let both: Vec<Point> = first
                    .iter()
                    .chain(&ink.strokes[a as usize + 1].points)
                    .copied()
                    .collect();
                (distances(&both), if s == a { 0 } else { first.len() })
            }
            _ => (distances(points), 0),
        };
        let local = |point: u32| {
            let p = (point as usize).checked_sub(skip)?;
            (p > 0 && p < points.len()).then_some(p as u32)
        };
        let frame = |p| map.partition_point(|&sample| sample < [s, p]);
        for pair in owners.windows(2) {
            let (i, left) = pair[0];
            let (j, right) = pair[1];
            let Some(point) = expected
                .remove(&(i, j))
                .and_then(|f| project(&cuts, f))
                .and_then(local)
            else {
                uncertain(i, j);
                continue;
            };
            // Only test cuts within one frame that keep both label runs
            // intact. Move both sides together to preserve trace coverage.
            let (a, b) = (ranges[i][left], ranges[j][right]);
            let at = frame(point);
            if a.end != b.start
                || point <= a.start
                || point >= b.end
                || at.abs_diff(frame(a.end)) > join_frames
                || at < frames[i].end
                || at > frames[j].start
            {
                uncertain(i, j);
                continue;
            }
            ranges[i][left].end = point;
            ranges[j][right].start = point;

            let cut = frame(a.end);
            let mut margin = Margin {
                left: pair[0],
                right: pair[1],
                earlier: a.end,
                later: a.end,
            };
            // Equal source indices can represent several frames. Do not
            // cross an emission or remove the last point of either letter.
            if cut > frames[i].end {
                let [stroke, p] = map[cut - 1];
                if stroke == s && p > a.start && frame(p) == cut - 1 {
                    margin.earlier = p;
                }
            }
            if cut < frames[j].start {
                let [stroke, p] = map[cut];
                if stroke == s && p + 1 < b.end && frame(p + 1) == cut + 1 {
                    margin.later = p + 1;
                }
            }
            margins.push(margin);
        }
    }
    for (i, j) in expected.into_keys() {
        uncertain(i, j);
    }
    margins
}

// Arc length at each possible cut (between samples), including both ends.
fn distances(points: &[Point]) -> Vec<f64> {
    let mut total = 0.;
    let mut cuts = Vec::with_capacity(points.len() + 1);
    cuts.push(0.);
    for pair in points.windows(2) {
        let dx = f64::from(pair[1].x) - f64::from(pair[0].x);
        let dy = f64::from(pair[1].y) - f64::from(pair[0].y);
        let d = dx.hypot(dy);
        cuts.push(total + d / 2.);
        total += d;
    }
    cuts.push(total);
    cuts
}

fn project(cuts: &[f64], fraction: f64) -> Option<u32> {
    let total = cuts[cuts.len() - 1];
    let at = fraction * total;
    if !at.is_finite() || at <= 0. || at >= total {
        return None;
    }
    let right = cuts.partition_point(|&d| d < at);
    Some(if at - cuts[right - 1] <= cuts[right] - at {
        right - 1
    } else {
        right
    } as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FrenchHand;
    use inkcommons_recognizer::Stroke;

    fn ranges(cut: u32) -> Vec<Vec<InkRange>> {
        vec![
            vec![InkRange {
                stroke: 0,
                start: 0,
                end: cut,
            }],
            vec![InkRange {
                stroke: 0,
                start: cut,
                end: 8,
            }],
        ]
    }

    fn two_letters(cut: u32, frames: [Range<usize>; 2]) -> Evidence {
        let model = Layout {
            text: "ab",
            hand: FrenchHand::Ecole,
            seed: 7,
            ink: Ink {
                strokes: vec![Stroke {
                    points: (0..8).map(|p| Point::new(p as f32, 0.)).collect(),
                }],
            },
            ranges: ranges(cut),
            settings: Default::default(),
            marks: Default::default(),
        };
        let source = Alignment {
            ranges: ranges(4),
            complete: [0].into(),
        };
        let mut control = source.clone();
        let mut decisions = vec![Status::Compared; 2];
        let map: Vec<_> = (0..8).map(|p| [0, p]).collect();
        let margins = check_joins(
            &model.ink,
            &map,
            &frames,
            &mut control,
            &model,
            &mut decisions,
            1,
            None,
        );
        Evidence {
            source,
            control,
            decisions,
            counted: None,
            margins,
        }
    }

    #[test]
    fn one_frame_controls_preserve_every_point_and_never_cross_an_emission() {
        let test = two_letters(5, [1..2, 6..7]);
        assert_eq!(test.decisions, [Status::Compared; 2]);
        assert_eq!(test.control.ranges, ranges(5));
        assert_eq!(test.shifted(false).unwrap().ranges, ranges(3));
        assert_eq!(test.shifted(true).unwrap().ranges, ranges(5));
        assert_eq!(test.source.ranges, ranges(4));

        let adjacent = two_letters(4, [3..4, 4..5]);
        assert!(adjacent.shifted(false).is_none());
        assert!(adjacent.shifted(true).is_none());
        for test in [two_letters(6, [1..2, 6..7]), two_letters(5, [3..4, 4..5])] {
            assert_eq!(test.decisions, [Status::UncertainBoundary; 2]);
            assert_eq!(test.control.ranges, test.source.ranges);
        }
    }

    fn r(stroke: u32, start: u32, end: u32) -> InkRange {
        InkRange { stroke, start, end }
    }

    /// Horizontal strokes from `x0`, `n` samples 1 apart, at height `y`.
    fn line(strokes: &[(f32, u32, f32)]) -> Ink {
        Ink {
            strokes: strokes
                .iter()
                .map(|&(x0, n, y)| Stroke {
                    points: (0..n).map(|p| Point::new(x0 + p as f32, y)).collect(),
                })
                .collect(),
        }
    }

    /// « ai »: one body stroke for both letters and a dot over the i.
    fn dotted() -> Layout<'static> {
        Layout {
            text: "ai",
            hand: FrenchHand::Ecole,
            seed: 7,
            ink: line(&[(0., 8, 0.), (6., 2, -2.)]),
            ranges: vec![vec![r(0, 0, 4)], vec![r(0, 4, 8), r(1, 0, 2)]],
            settings: Default::default(),
            marks: [1].into(),
        }
    }

    #[test]
    fn a_line_stroke_count_names_a_single_letter() {
        let model = dotted();
        let undotted = line(&[(0., 8, 0.)]);
        let source = [vec![r(0, 0, 4)], vec![r(0, 4, 8)]];
        assert_eq!(locate_count_change(&undotted, &source, &model), Some(1));
        // Two letters differ, or the line has as many strokes as the model.
        let unlinked = [vec![], vec![r(0, 4, 8)]];
        assert_eq!(locate_count_change(&undotted, &unlinked, &model), None);
        let moved = [vec![r(0, 0, 4), r(1, 0, 2)], vec![r(0, 4, 8)]];
        assert_eq!(locate_count_change(&model.ink, &moved, &model), None);
        // An extra lift inside the a.
        let split = line(&[(0., 2, 0.), (2., 6, 0.), (6., 2, -2.)]);
        let parts = [vec![r(0, 0, 2), r(1, 0, 2)], vec![r(1, 2, 6), r(2, 0, 2)]];
        assert_eq!(locate_count_change(&split, &parts, &model), Some(0));
        assert_eq!(lift_between(&split, &parts[0]), Some(0));
        assert_eq!(lift_between(&split, &parts[1][..1]), None);
    }

    #[test]
    fn a_mark_given_to_a_neighbour_blocks_the_count() {
        let ink = dotted().ink;
        let own = [vec![r(0, 0, 4)], vec![r(0, 4, 8), r(1, 0, 2)]];
        assert!(marks_near_owners(&ink, &own, &[1]));
        let neighbour = [vec![r(0, 0, 4), r(1, 0, 2)], vec![r(0, 4, 8)]];
        assert!(!marks_near_owners(&ink, &neighbour, &[1]));
    }
}
