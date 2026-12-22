//! Optional tie-break between two existing readings of one pen path.
//! Neither layout, segmentation nor a digit may change.
#[cfg(feature = "math-upper-bowl")]
use crate::bowl::supports;
use crate::bowl::{detect, signed_area};
#[cfg(feature = "math-upper-bowl")]
use crate::math::MathCandidate;
#[cfg(feature = "math-upper-bowl")]
use crate::Ink;
use crate::Point;

// Find a crossing of the descending stem with the returning stroke.
// Ignore the outgoing connector after that crossing. Its length and
// direction can otherwise cancel the area of a real lower loop.
fn loop_area(tail: &[Point]) -> Option<f64> {
    let low = (0..tail.len()).max_by(|&i, &j| tail[i].y.total_cmp(&tail[j].y))?;
    let depth = f64::from(tail[low].y) - f64::from(tail[0].y);
    let delta = |a: Point, b: Point| {
        (
            f64::from(b.x) - f64::from(a.x),
            f64::from(b.y) - f64::from(a.y),
        )
    };
    let cross = |a: (f64, f64), b: (f64, f64)| a.0 * b.1 - a.1 * b.0;
    for j in low..tail.len() - 1 {
        let c = tail[j];
        let up = delta(c, tail[j + 1]);
        if up.1 >= 0. {
            continue;
        }
        for i in 0..low.min(j.saturating_sub(2)) {
            let a = tail[i];
            let down = delta(a, tail[i + 1]);
            let det = cross(down, up);
            if down.1 <= 0. || det == 0. {
                continue;
            }
            let offset = delta(a, c);
            let u = cross(offset, up) / det;
            let v = cross(offset, down) / det;
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                continue;
            }
            let y = f64::from(a.y) + u * down.1;
            if f64::from(tail[low].y) - y < 0.35 * depth {
                continue;
            }
            let x = f64::from(a.x) + u * down.0;
            let mut contour = vec![Point::new(x as f32, y as f32)];
            contour.extend_from_slice(&tail[i + 1..=j]);
            return Some(signed_area(&contour));
        }
    }
    None
}

pub(super) fn loop_evidence(points: &[Point]) -> Option<crate::bowl::Evidence> {
    let bowl = detect(points)?;
    let mut evidence = bowl.measure(points, 0)?;
    evidence.lower_area = loop_area(&points[bowl.tip..])?;
    Some(evidence)
}

#[cfg(feature = "math-upper-bowl")]
pub(super) fn prefer(ink: &Ink, strokes: &[u32], list: &mut [MathCandidate]) {
    let [first, next, ..] = list else { return };
    if !first.unassigned.is_empty()
        || !next.unassigned.is_empty()
        || first.symbols.len() != next.symbols.len()
        || first.relations != next.relations
        || next.score <= 0.
        || first
            .symbols
            .iter()
            .zip(&next.symbols)
            .any(|(a, b)| a.ink != b.ink)
    {
        return;
    }
    let mut edits = first
        .symbols
        .iter()
        .zip(&next.symbols)
        .filter(|(a, b)| a.label != b.label);
    let Some((from, to)) = edits.next() else {
        return;
    };
    if edits.next().is_some() || to.score < f64::from(crate::math_parse::COMBINED_FLOOR) {
        return;
    }
    let target = match (from.label.as_str(), to.label.as_str()) {
        ("g", "y") => 'y',
        ("y", "g") => 'g',
        _ => return,
    };
    let [range] = from.ink.as_slice() else { return };
    let Some(&id) = strokes.get(range.stroke as usize) else {
        return;
    };
    let Some(path) = ink.strokes.get(id as usize) else {
        return;
    };
    let points = &path.points;
    if range.start != 0 || range.end as usize != points.len() {
        return;
    }
    let Some(evidence) = loop_evidence(points) else {
        return;
    };
    // For a near miss on a g (small gap but no contact), still require
    // close scores. A closed contour or a clear opening is stronger.
    let close = next.score * 2. > first.score && to.score * 2. > from.score;
    if supports(evidence, target) && (target == 'y' || evidence.contact || close) {
        // Keep the weaker score as a ceiling for both, as in scope repair.
        first.score = next.score;
        list.swap(0, 1);
    }
}

#[cfg(all(test, feature = "math-upper-bowl"))]
mod tests {
    use super::*;
    use crate::math::MathSymbol;
    use crate::{InkRange, Point, Stroke};

    fn sample(closed: bool) -> Ink {
        let path = [
            (2., 0.),
            (0., 0.),
            (0., 1.),
            (1., 2.),
            (2., 0.),
            (2., 5.),
            (1., 6.),
            (0., 5.),
            (3., 3.),
        ];
        Ink {
            strokes: vec![Stroke {
                points: path[usize::from(!closed)..]
                    .iter()
                    .map(|&(x, y)| Point::new(x, y))
                    .collect(),
            }],
        }
    }

    fn reading(ink: &Ink, label: &str, score: f64) -> MathCandidate {
        MathCandidate {
            score,
            symbols: vec![MathSymbol {
                label: label.into(),
                score,
                ink: vec![InkRange {
                    stroke: 0,
                    start: 0,
                    end: ink.strokes[0].points.len() as u32,
                }],
                alternatives: vec![],
            }],
            relations: vec![],
            latex: label.into(),
            mathml: format!("<math><mi>{label}</mi></math>"),
            unassigned: vec![],
        }
    }

    #[test]
    fn only_the_upper_arc_changes_and_the_entire_reading_moves() {
        for (closed, correct, wrong) in [(true, "g", "y"), (false, "y", "g")] {
            let ink = sample(closed);
            let mut list = [reading(&ink, wrong, 0.6), reading(&ink, correct, 0.4)];
            let expected = list[1].clone();
            prefer(&ink, &[0], &mut list);
            assert_eq!(list[0], expected);
            assert_eq!(list[1].latex, wrong);
            assert!(list[0].score >= list[1].score);
            let after = list.clone();
            prefer(&ink, &[0], &mut list);
            assert_eq!(list, after);
        }
    }

    #[test]
    fn protect_digits_incomplete_strokes_ambiguous_gaps_and_unsupported_readings() {
        let mut ink = sample(false);
        for (first, next, score) in [("9", "y", 0.4), ("g", "9", 0.4), ("g", "y", 0.001)] {
            let mut list = [reading(&ink, first, 0.6), reading(&ink, next, score)];
            let original = list.clone();
            prefer(&ink, &[0], &mut list);
            assert_eq!(list, original);
        }
        let mut list = [reading(&ink, "g", 0.6), reading(&ink, "y", 0.4)];
        list[1].symbols[0].ink[0].start = 1;
        prefer(&ink, &[0], &mut list);
        assert_eq!(list[0].latex, "g");
        list[0].symbols[0].ink[0].start = 1;
        prefer(&ink, &[0], &mut list);
        assert_eq!(list[0].latex, "g");
        ink.strokes[0].points.insert(0, Point::new(1., 0.));
        let mut list = [reading(&ink, "g", 0.6), reading(&ink, "y", 0.4)];
        prefer(&ink, &[0], &mut list);
        assert_eq!(list[0].latex, "g");
    }

    #[test]
    fn ignore_exit_length_but_require_a_real_lower_loop() {
        for exit in [2., 3., 6.] {
            let mut ink = sample(false);
            let last = ink.strokes[0].points.last_mut().unwrap();
            *last = Point::new(exit, 5. - exit * 0.6);
            let mut list = [reading(&ink, "g", 0.6), reading(&ink, "y", 0.4)];
            prefer(&ink, &[0], &mut list);
            assert_eq!(list[0].latex, "y");
        }
        let mut ink = sample(false);
        ink.strokes[0].points.last_mut().unwrap().x = 1.;
        let mut list = [reading(&ink, "g", 0.6), reading(&ink, "y", 0.4)];
        prefer(&ink, &[0], &mut list);
        assert_eq!(list[0].latex, "g");
    }

    #[test]
    fn clear_shape_can_outweigh_an_optical_preference() {
        for (closed, correct, wrong) in [(true, "g", "y"), (false, "y", "g")] {
            let ink = sample(closed);
            let mut list = [reading(&ink, wrong, 0.95), reading(&ink, correct, 0.05)];
            prefer(&ink, &[0], &mut list);
            assert_eq!(list[0].latex, correct);
        }
    }
}
