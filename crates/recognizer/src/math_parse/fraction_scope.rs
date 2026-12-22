//! Guard a clear fraction boundary against a token-prior inversion.
//! Runs on complete decoder graphs before n-best truncation.
use super::{MathCandidate, MathRelation, Region, Relation};

/// A competing scope may use at most the visual winner's prior multiplier.
/// Leave all other scores and the raw ranking mechanism intact.
pub(super) fn limit(region: &Region, readings: &[MathCandidate], factors: &mut [f64]) {
    let Some((i, best)) = readings
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.score.total_cmp(&b.1.score))
    else {
        return;
    };
    if best.symbols.len() > 128
        || !best.unassigned.is_empty()
        || !best
            .relations
            .iter()
            .any(|e| e.relation == Relation::Above && best.symbols[e.parent as usize].label == "-")
        || readings
            .iter()
            .enumerate()
            .any(|(j, c)| j != i && c.score == best.score && c.latex != best.latex)
    {
        return;
    }
    let ceiling = factors[i];
    for (j, other) in readings.iter().enumerate() {
        if other.score < best.score
            && other.score * factors[j] >= best.score * ceiling
            && overreach(region, best, other) == Some(true)
        {
            factors[j] = ceiling;
        }
    }
}

// Candidate indices follow canonical traversal. Moving a chunk across a
// fraction changes this order, so compare edges in the visual graph's IDs.
fn overreach(region: &Region, best: &MathCandidate, other: &MathCandidate) -> Option<bool> {
    if best.symbols.len() != other.symbols.len() || !other.unassigned.is_empty() {
        return None;
    }
    let ids: Vec<_> = other
        .symbols
        .iter()
        .map(|s| {
            best.symbols
                .iter()
                .position(|v| s.label == v.label && s.ink == v.ink)
                .map(|i| i as u32)
        })
        .collect::<Option<_>>()?;
    let mut changes = other
        .relations
        .iter()
        .map(|e| MathRelation {
            parent: ids[e.parent as usize],
            child: ids[e.child as usize],
            relation: e.relation,
        })
        .filter(|e| !best.relations.contains(e));
    let moved = changes.next()?;
    if changes.next().is_some() || moved.relation != Relation::Right {
        return None;
    }
    let op = moved.child;
    let bar = best
        .relations
        .iter()
        .find(|e| e.child == op && e.relation == Relation::Right)?
        .parent;
    if best.symbols[bar as usize].label != "-"
        || !matches!(best.symbols[op as usize].label.as_str(), "+" | "-")
    {
        return None;
    }

    let child = |id, rel| {
        best.relations
            .iter()
            .find(|e| e.parent == id && e.relation == rel)
            .map(|e| e.child)
    };
    let bounds = |id: u32| {
        best.symbols[id as usize]
            .ink
            .iter()
            .flat_map(|r| {
                &region.ink.strokes[region.strokes[r.stroke as usize] as usize].points
                    [r.start as usize..r.end as usize]
            })
            .fold(
                (
                    f32::INFINITY,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                    f32::NEG_INFINITY,
                ),
                |(l, t, r, b), p| (l.min(p.x), t.min(p.y), r.max(p.x), b.max(p.y)),
            )
    };
    let (left, top, right, bottom) = bounds(bar);
    let width = right - left;
    let axis = (top + bottom) * 0.5;
    let (x, y, _, last) = bounds(op);
    let operand = child(op, Relation::Right)?;
    if width <= 0.
        || bottom - top > 0.2 * width
        || x <= right + 0.1 * width
        || bounds(operand).0 <= right
    {
        return None;
    }

    // Both rows must sit astride the bar. The changed edge must have
    // left the end of one of these rows, never a script or nested root.
    let mut found = false;
    let mut reach = 0.35 * width;
    for rel in [Relation::Above, Relation::Below] {
        let mut id = child(bar, rel)?;
        loop {
            let (l, t, r, b) = bounds(id);
            if !(left..=right).contains(&((l + r) * 0.5))
                || (if rel == Relation::Above {
                    b >= axis
                } else {
                    t <= axis
                })
            {
                return None;
            }
            reach = reach.min(0.8 * ((t + b) * 0.5 - axis).abs());
            let Some(next) = child(id, Relation::Right) else {
                break;
            };
            id = next;
        }
        found |= id == moved.parent;
    }
    Some(found && ((y + last) * 0.5 - axis).abs() <= reach)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{math::MathSymbol, Ink, InkRange, Point, Stroke};
    use inkcommons_math::LabelGraph;

    // Canonical order moves the denominator. Match symbols by ink, not index.
    fn reading(latex: &str, score: f64) -> MathCandidate {
        let graph = LabelGraph::from_latex(latex).unwrap();
        let symbols = graph
            .symbols
            .iter()
            .map(|s| {
                let label = s.symbol.latex();
                let stroke = ["-", "a", "b", "c", "+", "z"]
                    .iter()
                    .position(|&x| x == label)
                    .unwrap() as u32;
                MathSymbol {
                    label: label.into(),
                    ink: vec![InkRange {
                        stroke,
                        start: 0,
                        end: 2,
                    }],
                    score: 1.,
                    alternatives: vec![],
                }
            })
            .collect();
        MathCandidate {
            score,
            symbols,
            relations: graph
                .edges
                .iter()
                .map(|e| MathRelation {
                    parent: e.parent as u32,
                    child: e.child as u32,
                    relation: e.relation,
                })
                .collect(),
            unassigned: vec![],
            latex: graph.canonical_latex().unwrap(),
            mathml: graph.mathml().unwrap(),
        }
    }

    fn ink(end: f32, y: f32) -> Ink {
        Ink {
            strokes: [
                (0., 0., end, 1.),
                (-2., -26., 9., -8.),
                (14., -26., 28., -8.),
                (10., 7., 20., 23.),
                (45., y - 6., 57., y + 6.),
                (61., -9., 70., 6.),
            ]
            .into_iter()
            .map(|(x, y, u, v)| Stroke {
                points: vec![Point::new(x, y), Point::new(u, v)],
            })
            .collect(),
        }
    }

    fn factors(ink: &Ink, second: MathCandidate) -> [f64; 2] {
        let first = reading(r"\frac{ab}{c}+z", 0.9);
        let mut f = [0.6, 0.8];
        let region = Region {
            ink,
            strokes: &[0, 1, 2, 3, 4, 5],
            pairs: &[],
            scale: 1.,
        };
        limit(&region, &[first, second], &mut f);
        f
    }

    #[test]
    fn only_a_clear_overshoot_can_limit_the_prior() {
        for latex in [r"\frac{ab+z}{c}", r"\frac{ab}{c+z}"] {
            let other = reading(latex, 0.88);
            assert_eq!(factors(&ink(32., -4.), other.clone()), [0.6, 0.6]);
            for ambiguous in [
                ink(46., 0.),
                ink(72., 0.),
                ink(32., -20.),
                ink(32., 26.),
                ink(0., 0.),
            ] {
                assert_eq!(factors(&ambiguous, other.clone()), [0.6, 0.8]);
            }
        }
    }

    #[test]
    fn preserve_different_labels_ownership_scripts_and_visual_winners() {
        let mut label = reading(r"\frac{ab+z}{c}", 0.88);
        label.symbols[1].label = "x".into();
        let mut owner = reading(r"\frac{ab+z}{c}", 0.88);
        owner.symbols[1].ink[0].end = 1;
        for other in [
            label,
            owner,
            reading(r"\frac{a^b+z}{c}", 0.88),
            reading(r"\frac{ab+z}{c}", 0.93),
            reading(r"\frac{ab+z}{c}", 0.9),
        ] {
            assert_eq!(factors(&ink(32., 0.), other), [0.6, 0.8]);
        }
    }
}
