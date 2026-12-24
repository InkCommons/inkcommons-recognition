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

    check_marks(ink, &source.ranges, &reference.ranges, &mut decisions)?;
    let mut control = source.clone();
    let margins = check_joins(
        ink,
        &line.index_map,
        &aligned.frames,
        &mut control,
        reference,
        &mut decisions,
        join_frames,
    );
    Ok(Evidence {
        source,
        control,
        decisions,
        margins,
    })
}

// M5.2 attaches a mark to a word. Merely landing in the same word is
// insufficient: the mark must be unresolved with attachment disabled.
fn check_marks(
    ink: &Ink,
    source: &[Vec<InkRange>],
    reference: &[Vec<InkRange>],
    decisions: &mut [Status],
) -> Result<(), String> {
    if !source
        .iter()
        .chain(reference)
        .any(|ranges| ranges.len() > 1)
    {
        return Ok(());
    }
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
    let mut owner = vec![None; ink.strokes.len()];
    for (id, word) in attached.lines.iter().flat_map(|l| &l.words).enumerate() {
        for &s in word {
            owner[s as usize] = Some(id);
        }
    }
    let isolated = source.len() == 1;
    for ((parts, target), status) in source.iter().zip(reference).zip(decisions) {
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
        if bare.overflow
            || attached.overflow
            || word.is_none()
            || parts.iter().any(|r| owner[r.stroke as usize] != word)
            || (!split && (marks + 1 != parts.len() || parts.len() != target.len()))
        {
            *status = Status::UnconfirmedMark;
        }
    }
    Ok(())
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

fn check_joins(
    ink: &Ink,
    map: &[[u32; 2]],
    frames: &[Range<usize>],
    alternate: &mut Alignment,
    model: &Layout<'_>,
    decisions: &mut [Status],
    join_frames: usize,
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
        let cuts = distances(&ink.strokes[s as usize].points);
        let frame = |p| map.partition_point(|&sample| sample < [s, p]);
        for pair in owners.windows(2) {
            let (i, left) = pair[0];
            let (j, right) = pair[1];
            let Some(point) = expected.remove(&(i, j)).and_then(|f| project(&cuts, f)) else {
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
        );
        Evidence {
            source,
            control,
            decisions,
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
}
