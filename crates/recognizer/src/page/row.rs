//! Geometry experiments on a fixed list. Each move must preserve
//! all stroke assignments and be justified by a single geometric edit.
use crate::math::{MathCandidate, MathSymbol};
use crate::{Ink, Stroke};
#[cfg(any(feature = "math-minus-row", feature = "math-nine-tail"))]
use inkcommons_math::Relation;

pub(super) fn whole<'a>(ink: &'a Ink, symbol: &MathSymbol) -> Option<&'a Stroke> {
    let [r] = symbol.ink.as_slice() else {
        return None;
    };
    let path = ink.strokes.get(r.stroke as usize)?;
    (r.start == 0 && r.end as usize == path.points.len() && r.end > 1).then_some(path)
}

// Restrict the search to short complete readings. Move the entire graph
// and cap displaced scores at the selected score, as in scope repair.
#[cfg(any(feature = "math-minus-row", feature = "math-nine-tail"))]
fn move_match(
    list: &mut [MathCandidate],
    accepts: impl Fn(&MathCandidate, &MathCandidate) -> bool,
) -> bool {
    let Some(first) = list.first() else {
        return false;
    };
    if !first.unassigned.is_empty() || first.symbols.len() > 8 {
        return false;
    }
    let Some((i, candidate)) = list.iter().enumerate().take(16).skip(1).find(|(_, other)| {
        other.score > 0.
            && other.unassigned.is_empty()
            && first.symbols.len() == other.symbols.len()
            && first
                .symbols
                .iter()
                .zip(&other.symbols)
                .all(|(a, b)| a.ink == b.ink)
            && accepts(first, other)
    }) else {
        return false;
    };
    let score = candidate.score;
    for prior in &mut list[..i] {
        prior.score = score;
    }
    list[..=i].rotate_right(1);
    true
}

#[cfg(feature = "math-minus-row")]
fn shape(c: &MathCandidate, last: Relation) -> bool {
    c.relations.len() == 2
        && c.relations
            .iter()
            .any(|r| r.parent == 0 && r.child == 1 && r.relation == Relation::Right)
        && c.relations
            .iter()
            .any(|r| r.parent == 1 && r.child == 2 && r.relation == last)
}

#[cfg(feature = "math-minus-row")]
fn subtraction(ink: &Ink, first: &MathCandidate, other: &MathCandidate) -> bool {
    shape(first, Relation::Sub)
        && shape(other, Relation::Right)
        && first
            .symbols
            .iter()
            .zip(&other.symbols)
            .all(|(a, b)| a.label == b.label)
        && aligned(ink, first)
}

#[cfg(any(feature = "math-minus-row", feature = "math-late-row"))]
pub(super) fn aligned(ink: &Ink, first: &MathCandidate) -> bool {
    use super::Node;
    let [lhs, op, rhs] = first.symbols.as_slice() else {
        return false;
    };
    if op.label != "-" || rhs.label.len() != 1 || !rhs.label.as_bytes()[0].is_ascii_digit() {
        return false;
    }
    let bounds = |s| whole(ink, s).and_then(|path| Node::new(path).ok());
    let (Some(a), Some(bar), Some(b)) = (bounds(lhs), bounds(op), bounds(rhs)) else {
        return false;
    };
    aligned_boxes(a, bar, b)
}

#[cfg(any(feature = "math-minus-row", feature = "math-late-row"))]
pub(super) fn aligned_boxes(a: super::Node, bar: super::Node, b: super::Node) -> bool {
    // Require a genuine horizontal separator, crossing the middle half
    // of the digit. A descender may extend far below the operator.
    let axis = bar.y();
    bar.flat()
        && bar.w() > 0.
        && a.right < bar.left
        && bar.right < b.left
        && b.h() >= 0.5 * a.h()
        && b.h() <= 2. * a.h()
        && a.h() > 0.
        && (b.y() - axis).abs() <= 0.25 * b.h()
        && a.top < axis
        && a.bottom > axis
        && (a.top - b.top).abs() <= 0.4 * b.h()
}

#[cfg(feature = "math-nine-tail")]
fn digit(ink: &Ink, first: &MathCandidate, other: &MathCandidate) -> bool {
    // Restrict digit repair to a horizontal chain. A misplaced exponent
    // on a misread fraction is a layout failure, not digit evidence.
    if first.relations != other.relations
        || first
            .relations
            .iter()
            .any(|e| e.relation != Relation::Right)
    {
        return false;
    }
    let mut edits = first
        .symbols
        .iter()
        .zip(&other.symbols)
        .filter(|(a, b)| a.label != b.label);
    let Some((from, to)) = edits.next() else {
        return false;
    };
    if edits.next().is_some()
        || from.label != "g"
        || to.label != "9"
        || to.score < f64::from(crate::math_parse::COMBINED_FLOOR)
    {
        return false;
    }
    let Some(stroke) = whole(ink, from) else {
        return false;
    };
    descending_nine(&stroke.points)
}

#[cfg(any(feature = "math-nine-tail", feature = "math-late-rank"))]
pub(super) fn descending_nine(p: &[crate::Point]) -> bool {
    let Some(bowl) = crate::bowl::detect(p) else {
        return false;
    };
    let Some(e) = bowl.measure(p, 0) else {
        return false;
    };
    // A genuine upper contact and sustained descent are required.
    // A sizeable upward hook is evidence against this digit hypothesis.
    if !e.contact || e.upper_area > -0.15 {
        return false;
    }
    let tip = p[bowl.tip];
    let h = f64::from(p[bowl.bottom].y) - f64::from(tip.y);
    let tail = &p[bowl.tip..];
    let end = tail[tail.len() - 1];
    let mut lowest = f64::from(tip.y);
    let mut right = f64::from(tip.x);
    for q in tail {
        lowest = lowest.max(f64::from(q.y));
        right = right.max(f64::from(q.x));
        if lowest - f64::from(q.y) > 0.08 * h {
            return false;
        }
    }
    lowest - f64::from(tip.y) >= 1.5 * h && right - f64::from(end.x) >= 0.35 * h
}

// Check the left operand once, keeping the validated layout and digit.
#[cfg(feature = "math-row-bowl")]
fn recheck_opening(ink: &Ink, list: &mut [MathCandidate]) {
    let lhs = &list[0].symbols[0];
    if lhs.label != "g" {
        return;
    }
    let Some(evidence) =
        whole(ink, lhs).and_then(|path| super::upper_bowl::loop_evidence(&path.points))
    else {
        return;
    };
    if crate::bowl::supports(evidence, 'y') {
        move_match(list, |a, b| {
            a.relations == b.relations
                && b.symbols[0].label == "y"
                && b.symbols[0].score >= f64::from(crate::math_parse::COMBINED_FLOOR)
                && a.symbols[1].label == b.symbols[1].label
                && a.symbols[2].label == b.symbols[2].label
        });
    }
}

#[cfg(any(feature = "math-minus-row", feature = "math-nine-tail"))]
pub(super) fn prefer(ink: &Ink, list: &mut [MathCandidate]) {
    #[cfg(all(feature = "math-minus-row", not(feature = "math-row-bowl")))]
    move_match(list, |a, b| subtraction(ink, a, b));
    #[cfg(feature = "math-row-bowl")]
    if move_match(list, |a, b| subtraction(ink, a, b))
        || (cfg!(feature = "math-horizontal-bowl")
            && list
                .first()
                .is_some_and(|c| shape(c, Relation::Right) && aligned(ink, c)))
    {
        recheck_opening(ink, list);
    }
    #[cfg(feature = "math-nine-tail")]
    move_match(list, |a, b| digit(ink, a, b));
}

#[cfg(all(test, any(feature = "math-minus-row", feature = "math-nine-tail")))]
mod tests {
    #[cfg(feature = "math-row-bowl")]
    #[test]
    fn recheck_open_bowl_only_on_supported_rows() {
        let mut ink = sample();
        ink.strokes[0].points = [
            (0., 0.),
            (0., 1.),
            (1., 2.),
            (2., 0.),
            (2., 3.),
            (1., 4.5),
            (0., 3.75),
            (3., 2.25),
        ]
        .into_iter()
        .map(|(x, y)| Point::new(x, y))
        .collect();
        let base = [
            reading("g", Relation::Sub, 0.8),
            reading("g", Relation::Right, 0.2),
            reading("y", Relation::Sub, 0.15),
            reading("y", Relation::Right, 0.1),
        ];
        let mut list = base.clone();
        prefer(&ink, &mut list);
        assert_eq!(list[0], base[3]);
        assert!(list.windows(2).all(|p| p[0].score >= p[1].score));
        let mut unchanged = [base[1].clone(), base[3].clone()];
        prefer(&ink, &mut unchanged);
        if cfg!(feature = "math-horizontal-bowl") {
            assert_eq!(unchanged[0], base[3]);
        } else {
            assert_eq!(unchanged[0], base[1]);
        }
        // A raised, incomplete or misaligned row must never trigger the
        // horizontal recheck, even when both label readings exist.
        for change in 0..4 {
            let mut other = ink.clone();
            let mut pair = [base[1].clone(), base[3].clone()];
            match change {
                0 => {
                    for point in &mut other.strokes[2].points {
                        point.y -= 4.;
                    }
                }
                1 => {
                    for c in &mut pair {
                        c.relations[1].relation = Relation::Sup;
                    }
                }
                2 => {
                    for c in &mut pair {
                        c.symbols[1].ink[0].start = 1;
                    }
                }
                _ => {
                    for c in &mut pair {
                        c.symbols[1].label = "+".into();
                    }
                }
            }
            let original = pair.clone();
            prefer(&other, &mut pair);
            assert_eq!(pair, original);
        }
        for failure in 0..5 {
            let mut list = base.clone();
            let mut example = ink.clone();
            match failure {
                0 => list[3].symbols[0].score = 0.001,
                1 => list[3].symbols[2].label = "7".into(),
                2 => list[3].symbols[0].ink[0].start = 1,
                3 => list[3].relations[1].relation = Relation::Sup,
                _ => {
                    example.strokes[0].points.insert(0, Point::new(2., 0.));
                    for c in &mut list {
                        c.symbols[0].ink[0].end += 1;
                    }
                }
            }
            prefer(&example, &mut list);
            assert_eq!(list[0].latex, "g-1");
        }
    }

    use super::*;
    use crate::math::{MathRelation, MathSymbol};
    use crate::{InkRange, Point, Stroke};

    fn sample() -> Ink {
        let path = |points: &[(f32, f32)]| Stroke {
            points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        };
        Ink {
            strokes: vec![
                path(&[
                    (2., 0.),
                    (0., 0.),
                    (0., 1.),
                    (1., 2.),
                    (2., 0.),
                    (2., 3.),
                    (1.8, 4.),
                    (0.5, 4.5),
                ]),
                path(&[(4., 1.), (6., 1.)]),
                path(&[(7., 1.), (8., 0.), (8., 2.5)]),
            ],
        }
    }

    fn reading(first: &str, last: Relation, score: f64) -> MathCandidate {
        MathCandidate {
            score,
            symbols: [first, "-", "1"]
                .iter()
                .enumerate()
                .map(|(i, label)| MathSymbol {
                    label: label.to_string(),
                    score: 0.1,
                    alternatives: vec![],
                    ink: vec![InkRange {
                        stroke: i as u32,
                        start: 0,
                        end: [8, 2, 3][i],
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
                    relation: last,
                },
            ],
            latex: if last == Relation::Right {
                format!("{first}-1")
            } else {
                format!("{first}-_{{1}}")
            },
            mathml: String::new(),
            unassigned: vec![],
        }
    }

    #[cfg(feature = "math-minus-row")]
    #[test]
    fn only_a_full_height_operand_can_replace_a_subscript() {
        let ink = sample();
        let base = [
            reading("g", Relation::Sub, 0.8),
            reading("g", Relation::Right, 0.2),
        ];
        let mut list = base.clone();
        prefer(&ink, &mut list);
        assert_eq!(list[0], base[1]);
        assert!(list[0].score >= list[1].score);
        for offset in [-2., 2.] {
            let mut shifted = ink.clone();
            for p in &mut shifted.strokes[2].points {
                p.y += offset;
            }
            let mut list = base.clone();
            prefer(&shifted, &mut list);
            assert_eq!(list, base);
        }
        let mut list = base.clone();
        list[1].symbols[2].ink[0].start = 1;
        prefer(&ink, &mut list);
        assert_eq!(list[0], base[0]);
    }

    #[cfg(feature = "math-nine-tail")]
    #[test]
    fn protect_hooks_loops_open_tops_and_weak_support() {
        let ink = sample();
        let base = [
            reading("g", Relation::Right, 0.9),
            reading("9", Relation::Right, 0.1),
        ];
        let mut list = base.clone();
        prefer(&ink, &mut list);
        assert_eq!(list[0], base[1]);
        for (i, x, y) in [(7, 0., 3.), (7, 3., 2.), (0, 0., 0.), (7, 1.8, 4.5)] {
            let mut other = ink.clone();
            other.strokes[0].points[i] = Point::new(x, y);
            let mut list = base.clone();
            prefer(&other, &mut list);
            assert_eq!(list, base);
        }
        let mut weak = base.clone();
        weak[1].symbols[0].score = 0.001;
        prefer(&ink, &mut weak);
        assert_eq!(weak[0], base[0]);
    }

    #[cfg(all(feature = "math-minus-row", feature = "math-nine-tail"))]
    #[test]
    fn two_independent_edits_require_two_available_alternatives() {
        let ink = sample();
        let mut list = [
            reading("g", Relation::Sub, 0.6),
            reading("g", Relation::Right, 0.3),
            reading("9", Relation::Right, 0.1),
        ];
        prefer(&ink, &mut list);
        assert_eq!(list[0].latex, "9-1");
        assert!(list.windows(2).all(|p| p[0].score >= p[1].score));
        let mut missing = [
            reading("g", Relation::Sub, 0.6),
            reading("9", Relation::Right, 0.1),
        ];
        prefer(&ink, &mut missing);
        assert_eq!(missing[0].latex, "g-_{1}");
    }

    #[cfg(feature = "math-nine-tail")]
    #[test]
    fn never_relabel_a_letter_in_a_script_or_a_structured_reading() {
        let ink = sample();
        for edge in [
            Relation::Sup,
            Relation::Sub,
            Relation::Inside,
            Relation::Above,
            Relation::Below,
        ] {
            let mut list = [
                reading("g", Relation::Right, 0.9),
                reading("9", Relation::Right, 0.1),
            ];
            for c in &mut list {
                c.symbols.rotate_left(1);
                c.symbols[1].label = "2".into();
                c.relations[1].relation = edge;
            }
            let original = list.clone();
            prefer(&ink, &mut list);
            assert_eq!(list, original);
        }
    }
}
