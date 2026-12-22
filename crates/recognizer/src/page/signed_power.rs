//! An isolated, raised minus and digit can form a negative exponent.
//! Only the attachment of the sign may change in an existing reading.
use super::Node;
use crate::math::{MathCandidate, MathSymbol};
use crate::Ink;
use inkcommons_math::Relation;

fn whole(ink: &Ink, symbol: &MathSymbol) -> Option<Node> {
    let [r] = symbol.ink.as_slice() else {
        return None;
    };
    let path = ink.strokes.get(r.stroke as usize)?;
    if r.start != 0 || r.end < 2 || r.end as usize != path.points.len() {
        return None;
    }
    Node::new(path).ok()
}

pub(super) fn raised(ink: &Ink, symbols: &[MathSymbol]) -> bool {
    let [base, sign, digit] = symbols else {
        return false;
    };
    if ink.strokes.len() != 3
        || !matches!(base.label.as_bytes(), [b] if b.is_ascii_alphanumeric())
        || sign.label != "-"
        || !matches!(digit.label.as_bytes(), [b'0'..=b'9'])
    {
        return false;
    }
    let (Some(a), Some(bar), Some(b)) = (whole(ink, base), whole(ink, sign), whole(ink, digit))
    else {
        return false;
    };
    raised_boxes(a, bar, b)
}

pub(super) fn raised_boxes(a: Node, bar: Node, b: Node) -> bool {
    // Screen y increases downwards. Neither a low index nor an operand
    // level with the bowl of a descending letter clears the upper edge.
    let h = b.h();
    a.h() > 0.
        && (0.2 * a.h()..=0.8 * a.h()).contains(&h)
        && bar.bottom.max(b.bottom) < a.top
        && a.top - b.bottom <= h
        && bar.flat()
        && bar.w() > 0.
        && bar.w() <= 1.5 * h
        && (bar.y() - b.y()).abs() <= 0.25 * h
        && a.right < bar.left
        && bar.right < b.left
        && a.gap(bar) <= 1.5 * h
        && bar.gap(b) <= h
}

pub(super) fn chain(c: &MathCandidate, attachment: Relation) -> bool {
    c.unassigned.is_empty()
        && c.relations.len() == 2
        && c.relations
            .iter()
            .any(|r| r.parent == 0 && r.child == 1 && r.relation == attachment)
        && c.relations
            .iter()
            .any(|r| r.parent == 1 && r.child == 2 && r.relation == Relation::Right)
}

pub(super) fn prefer(ink: &Ink, list: &mut [MathCandidate]) {
    let Some(first) = list.first() else {
        return;
    };
    if !chain(first, Relation::Right) || !raised(ink, &first.symbols) {
        return;
    }
    let Some((i, _)) = list.iter().take(16).enumerate().skip(1).find(|(_, other)| {
        other.score > 0.
            && chain(other, Relation::Sup)
            && first.symbols.len() == other.symbols.len()
            && first
                .symbols
                .iter()
                .zip(&other.symbols)
                .all(|(a, b)| a.label == b.label && a.ink == b.ink)
    }) else {
        return;
    };
    // Tie the selected reading with the leader. Preserve the scores and
    // relative order of every competing segmentation and label.
    list[i].score = first.score;
    list[..=i].rotate_right(1);
}

// Complete one missing combination without displacing any earlier reading.
// Reuse the entire horizontal symbol assignment and the raised edges.
// The final score is a ceiling for ordering only, not a new inference.
#[cfg(feature = "math-power-tail")]
pub(super) fn extend(ink: &Ink, n: usize, list: &mut Vec<MathCandidate>) {
    if list.len() < 2 || list.len() >= n.min(16) {
        return;
    }
    for row in list.iter() {
        if row.score <= 0. || !chain(row, Relation::Right) || !raised(ink, &row.symbols) {
            continue;
        }
        let Some(power) = list.iter().find(|p| {
            p.score > 0.
                && chain(p, Relation::Sup)
                && raised(ink, &p.symbols)
                && p.symbols[0].label != row.symbols[0].label
                && p.symbols[2].label == row.symbols[2].label
                && p.symbols
                    .iter()
                    .zip(&row.symbols)
                    .all(|(a, b)| a.ink == b.ink)
        }) else {
            continue;
        };
        let mut extra = row.clone();
        extra.relations.clone_from(&power.relations);
        let graph = crate::math_parse::candidate_graph(&extra);
        if graph.validate().is_err() {
            continue;
        }
        let (Ok(latex), Ok(mathml)) = (graph.canonical_latex(), graph.mathml()) else {
            continue;
        };
        if list.iter().any(|c| {
            c.latex == latex
                || (chain(c, Relation::Sup)
                    && c.symbols.len() == extra.symbols.len()
                    && c.symbols
                        .iter()
                        .zip(&extra.symbols)
                        .all(|(a, b)| a.ink == b.ink && a.label == b.label))
        }) {
            continue;
        }
        extra.latex = latex;
        extra.mathml = mathml;
        extra.score = extra.score.min(power.score).min(list[list.len() - 1].score);
        list.push(extra);
        return;
    }
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "math-power-tail")]
    fn donors() -> (Ink, Vec<MathCandidate>) {
        let (ink, [mut row, power]) = sample();
        row.symbols[0].label = "9".into();
        row.latex = "9 - 1".into();
        (ink, vec![row, power])
    }

    #[cfg(feature = "math-power-tail")]
    #[test]
    fn fill_one_free_slot_and_preserve_every_previous_score() {
        let (ink, mut list) = donors();
        let original = list.clone();
        extend(&ink, 16, &mut list);
        assert_eq!(list.len(), 3);
        assert_eq!(list[..2], original);
        let last = &list[2];
        assert_eq!(last.symbols, list[0].symbols);
        assert_eq!(last.relations, list[1].relations);
        assert_eq!(last.latex.replace(' ', ""), "9^{-1}");
        assert!(last.mathml.contains("msup"));
        assert_eq!(last.score, list[1].score);
        let once = list.clone();
        extend(&ink, 16, &mut list);
        assert_eq!(list, once);
    }

    #[cfg(feature = "math-power-tail")]
    #[test]
    fn no_replacement_no_unrelated_donors_no_flat_rows() {
        for case in 0..10 {
            let (mut ink, mut list) = donors();
            let limit = if case == 0 { 2 } else { 16 };
            match case {
                0 => (),
                1 => list[1].symbols[2].label = "2".into(),
                2 => list[1].symbols[1].ink[0].stroke = 0,
                3 => list[1].score = 0.,
                4 => list[0].symbols[0].ink[0].start = 1,
                5 => list[1].relations[1].relation = Relation::Sub,
                6 => list[1].symbols[0].label = "9".into(),
                7 => {
                    let r = list[1].symbols[0].ink[0];
                    list[0].unassigned.push(r);
                }
                8 => {
                    for s in &mut ink.strokes[1..] {
                        for p in &mut s.points {
                            p.y += 8.;
                        }
                    }
                }
                _ => list.resize(16, list[0].clone()),
            }
            let original = list.clone();
            extend(&ink, limit, &mut list);
            assert_eq!(list, original);
        }
    }

    use super::*;
    use crate::math::MathRelation;
    use crate::{InkRange, Point, Stroke};

    fn sample() -> (Ink, [MathCandidate; 2]) {
        let path = |x, y, u, v| Stroke {
            points: vec![Point::new(x, y), Point::new(u, v)],
        };
        // Write the sign last. The graph still follows reading order.
        let ink = Ink {
            strokes: vec![
                path(0., 10., 4., 20.),
                path(10., 4., 11., 8.),
                path(6., 6., 9., 6.),
            ],
        };
        let row = MathCandidate {
            score: 0.9,
            symbols: [("g", 0), ("-", 2), ("1", 1)]
                .into_iter()
                .map(|(label, stroke)| MathSymbol {
                    label: label.into(),
                    score: 0.99,
                    alternatives: vec![],
                    ink: vec![InkRange {
                        stroke,
                        start: 0,
                        end: 2,
                    }],
                })
                .collect(),
            relations: vec![
                MathRelation {
                    parent: 0,
                    child: 1,
                    relation: Relation::Right,
                },
                MathRelation {
                    parent: 1,
                    child: 2,
                    relation: Relation::Right,
                },
            ],
            unassigned: vec![],
            latex: "g-1".into(),
            mathml: String::new(),
        };
        let mut power = row.clone();
        power.relations[0].relation = Relation::Sup;
        power.relations.reverse();
        power.latex = "g^{-1}".into();
        power.score = 0.1;
        (ink, [row, power])
    }

    #[test]
    fn promotes_only_an_existing_power_without_depressing_other_scores() {
        let (ink, [row, mut power]) = sample();
        let mut other = row.clone();
        other.symbols[0].label = "y".into();
        other.score = 0.65;
        let mut list = [row.clone(), other.clone(), power.clone()];
        prefer(&ink, &mut list);
        power.score = row.score;
        assert_eq!(list, [power, row, other]);
        let once = list.clone();
        prefer(&ink, &mut list);
        assert_eq!(list, once);
    }

    #[test]
    fn rejects_rows_indices_overlaps_and_disconnected_marks() {
        let (ink, original) = sample();
        for (dx, dy) in [
            (0., 2.),
            (0., 8.),
            (0., 18.),
            (0., -3.),
            (-2., 0.),
            (6., 0.),
        ] {
            let mut moved = ink.clone();
            for point in moved.strokes[1..].iter_mut().flat_map(|s| &mut s.points) {
                point.x += dx;
                point.y += dy;
            }
            let mut list = original.clone();
            prefer(&moved, &mut list);
            assert_eq!(list, original);
        }
        let mut moved = ink;
        moved.strokes[2].points[0].y += 1.;
        let mut list = original.clone();
        prefer(&moved, &mut list);
        assert_eq!(list, original);
    }

    #[test]
    fn rejects_different_labels_coverage_and_script_scopes() {
        let (ink, original) = sample();
        for case in 0..8 {
            let mut list = original.clone();
            match case {
                0 => list[1].symbols[0].label = "9".into(),
                1 => list[1].symbols[1].ink[0].start = 1,
                2 => list[1].relations[0].relation = Relation::Sub,
                3 => list[1].relations[1].parent = 1,
                4 => list[0].relations[0].relation = Relation::Sub,
                5 => list[1].unassigned.push(original[0].symbols[0].ink[0]),
                6 => list.iter_mut().for_each(|c| c.symbols[0].ink[0].end = 1),
                _ => {
                    list[1].symbols.pop();
                }
            }
            let before = list.clone();
            prefer(&ink, &mut list);
            assert_eq!(list, before);
        }
        let mut list = vec![original[0].clone(); 16];
        list.push(original[1].clone());
        let before = list.clone();
        prefer(&ink, &mut list);
        assert_eq!(list, before);
    }
}
