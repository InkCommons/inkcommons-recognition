//! Optional last suggestion for an uncrossed seven read as a one.
//! Use only an alternative already scored on this exact stroke.
use super::Node;
#[cfg(feature = "uncrossed-seven")]
use crate::math::{MathRecognition, MathSymbol};
#[cfg(feature = "uncrossed-seven")]
use crate::math_parse::candidate_graph;
use crate::{Ink, Point};

fn distance(a: &Point, b: &Point) -> f64 {
    (f64::from(a.x) - f64::from(b.x)).hypot(f64::from(a.y) - f64::from(b.y))
}

pub(super) fn uncrossed(ink: &Ink, id: usize) -> bool {
    let stroke = &ink.strokes[id];
    let path = &stroke.points;
    let Ok(bounds) = Node::new(stroke) else {
        return false;
    };
    let h = bounds.h();
    if path.len() < 3 || h <= 0. || !(0.4..=1.).contains(&(bounds.w() / h)) {
        return false;
    }
    // A flat cap from the left to the rightmost point, followed by a
    // descending diagonal. Reject a rising hook, upright stem or long foot.
    let turn = path.iter().max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    let start = &path[0];
    let end = path.last().unwrap();
    if f64::from(start.x) - bounds.left > 0.08 * h
        || f64::from(start.y) - bounds.top > 0.13 * h
        || f64::from(turn.y) - bounds.top > 0.13 * h
        || bounds.bottom - f64::from(end.y) > 0.06 * h
        || bounds.right - f64::from(end.x) < 0.28 * h
        || bounds.length > 1.06 * (distance(start, turn) + distance(turn, end))
    {
        return false;
    }
    // Leave crossing strokes and overlapping neighbours to the segmenter.
    ink.strokes.iter().enumerate().all(|(i, other)| {
        i == id
            || Node::new(other).is_ok_and(|s| {
                s.right < bounds.left
                    || s.left > bounds.right
                    || s.bottom < bounds.top
                    || s.top > bounds.bottom
            })
    })
}

// A leaning one can satisfy the width and descent tests. Require the
// entire cap to stay within a narrow band relative to its span.
#[cfg(any(feature = "math-script-seven", feature = "math-return-seven"))]
pub(super) fn script_shape(ink: &Ink, id: usize) -> bool {
    if !uncrossed(ink, id) {
        return false;
    }
    let points = &ink.strokes[id].points;
    let first = &points[0];
    let (turn, right) = points
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.x.total_cmp(&b.1.x))
        .unwrap();
    let width = f64::from(right.x) - f64::from(first.x);
    width > 0.
        && points[..=turn]
            .iter()
            .all(|p| (f64::from(p.y) - f64::from(first.y)).abs() <= 0.13 * width)
}

#[cfg(feature = "uncrossed-seven")]
fn support(ink: &Ink, symbol: &MathSymbol) -> Option<f64> {
    let [range] = symbol.ink.as_slice() else {
        return None;
    };
    let id = range.stroke as usize;
    if symbol.label != "1"
        || range.start != 0
        || range.end as usize != ink.strokes.get(id)?.points.len()
    {
        return None;
    }
    let seven = symbol.alternatives.iter().find(|a| a.label == "7")?;
    (seven.score > 0. && seven.score <= symbol.score && uncrossed(ink, id)).then_some(seven.score)
}

#[cfg(feature = "uncrossed-seven")]
pub(super) fn suggest(ink: &Ink, n: usize, original: Option<&str>, out: &mut MathRecognition) {
    if n < 2 || out.partial {
        return;
    }
    let Some(first) = out
        .best()
        .filter(|c| c.unassigned.is_empty() && c.symbols.len() <= 32)
    else {
        return;
    };
    let mut matches = first
        .symbols
        .iter()
        .enumerate()
        .filter_map(|(i, s)| support(ink, s).map(|p| (i, p)));
    let Some((i, score)) = matches.next() else {
        return;
    };
    if matches.next().is_some() {
        return;
    }
    let mut c = first.clone();
    let digit = &mut c.symbols[i];
    // Relative support for the tail only. Never promote this reading.
    c.score *= score / digit.score;
    digit.label = "7".into();
    digit.score = score;
    digit
        .alternatives
        .retain(|a| a.label != "7" && a.score <= score);
    let graph = candidate_graph(&c);
    let (Ok(latex), Ok(mathml)) = (graph.canonical_latex(), graph.mathml()) else {
        return;
    };
    if out.candidates.iter().any(|other| other.latex == latex) {
        return;
    }
    c.latex = latex;
    c.mathml = mathml;
    if out.candidates.len() == n {
        // Spatial repair may have reserved the last slot for the original
        // reading. Keep both that fallback and the current first choice.
        let last = n - 1;
        if Some(out.candidates[last].latex.as_str()) == original {
            if n == 2 {
                return;
            }
            out.candidates.remove(last - 1);
        } else {
            out.candidates.pop();
        }
    }
    c.score = c.score.min(out.candidates.last().unwrap().score);
    out.candidates.push(c);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Stroke;

    fn pen(points: &[(f32, f32)]) -> Stroke {
        Stroke {
            points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        }
    }

    #[test]
    fn cap_and_diagonal_are_both_required() {
        let path = [(0., 0.), (6., 0.), (14., 1.), (10., 11.), (4., 23.)];
        let mut ink = Ink {
            strokes: vec![pen(&path)],
        };
        assert!(uncrossed(&ink, 0));
        ink.strokes.push(pen(&[(1., 11.), (13., 11.)]));
        assert!(!uncrossed(&ink, 0));
        for other in [
            &[(0., 8.), (14., 0.), (5., 23.)][..],         // slanted one
            &[(0., 0.), (14., 0.), (13., 23.)],            // negation
            &[(0., 0.), (14., 0.), (0., 23.), (13., 23.)], // Z
            &[(0., 0.), (14., 0.), (5., 12.), (12., 17.), (4., 23.)], // loop
            &[(0., 0.), (0., 0.), (0., 0.)],
        ] {
            assert!(!uncrossed(
                &Ink {
                    strokes: vec![pen(other)]
                },
                0
            ));
        }
    }
}
