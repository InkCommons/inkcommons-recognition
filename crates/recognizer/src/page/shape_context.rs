//! Optional geometric comparison inside a validated mathematical context.
use super::{row, signed_power, upper_bowl, Node};
use crate::math::{MathCandidate, MathSymbol};
use crate::Ink;
use inkcommons_math::Relation;

fn digit_bounds(ink: &Ink, s: &MathSymbol) -> Option<Node> {
    if !matches!(s.label.as_bytes(), [b'0'..=b'9']) {
        return None;
    }
    Node::new(row::whole(ink, s)?).ok()
}

// Check actual horizontal neighbours, even inside a numerator. Refuse
// a mark that itself carries a script, or whose neighbours sit off-row.
fn neighbors(ink: &Ink, first: &MathCandidate, i: usize) -> Option<(Node, Node)> {
    let (mut left, mut right) = (None, None);
    for edge in &first.relations {
        if edge.child as usize == i || edge.parent as usize == i {
            if edge.relation != Relation::Right {
                return None;
            }
            if edge.child as usize == i {
                left = first.symbols.get(edge.parent as usize);
            } else {
                right = first.symbols.get(edge.child as usize);
            }
        }
    }
    Some((digit_bounds(ink, left?)?, digit_bounds(ink, right?)?))
}

fn interior(ink: &Ink, first: &MathCandidate, i: usize, center: Node) -> bool {
    let Some((a, b)) = neighbors(ink, first, i) else {
        return false;
    };
    let h = center.h();
    h > 0.
        && a.right < center.left
        && center.right < b.left
        && [a, b].iter().all(|d| {
            (0.5 * h..=2. * h).contains(&d.h())
                && (center.y() - d.y()).abs() <= 0.25 * h
                && center.gap(*d) <= h
        })
}

fn target(ink: &Ink, first: &MathCandidate, i: usize) -> Option<&'static str> {
    let symbol = &first.symbols[i];
    let label = symbol.label.as_str();
    if !matches!(label, "g" | "y") {
        return None;
    }
    let path = row::whole(ink, symbol)?;
    let power = i == 0
        && signed_power::chain(first, Relation::Sup)
        && signed_power::raised(ink, &first.symbols);
    if !power && !interior(ink, first, i, Node::new(path).ok()?) {
        return None;
    }
    if row::descending_nine(&path.points) {
        return Some("9");
    }
    if !power {
        return None;
    }
    let evidence = upper_bowl::loop_evidence(&path.points)?;
    match label {
        "g" if crate::bowl::supports(evidence, 'y') => Some("y"),
        "y" if evidence.contact && crate::bowl::supports(evidence, 'g') => Some("g"),
        _ => None,
    }
}

// A full-height digit after a descender can be attached too low.
// Compare both neighbors with the entire path, including its descender.
#[cfg(feature = "math-inline-digit")]
fn inline_digit(ink: &Ink, first: &MathCandidate, other: &MathCandidate) -> bool {
    if !other.unassigned.is_empty()
        || other.score <= 0.
        || other.symbols.len() != first.symbols.len()
        || other.relations.len() != first.relations.len()
        || first
            .symbols
            .iter()
            .zip(&other.symbols)
            .any(|(a, b)| a.label != b.label || a.ink != b.ink)
    {
        return false;
    }
    let mut edits = first
        .relations
        .iter()
        .filter(|e| !other.relations.contains(e));
    let Some(&edge) = edits.next() else {
        return false;
    };
    if edits.next().is_some()
        || edge.relation != Relation::Sub
        || !other.relations.contains(&crate::math::MathRelation {
            relation: Relation::Right,
            ..edge
        })
    {
        return false;
    }
    // Require a terminal digit with no attached marks and no competing
    // branch from its parent. The left operand can start a numerator.
    if first
        .relations
        .iter()
        .any(|e| e.parent == edge.child || (e.parent == edge.parent && *e != edge))
    {
        return false;
    }
    let Some(prev) = first
        .relations
        .iter()
        .find(|e| e.child == edge.parent && e.relation == Relation::Right)
    else {
        return false;
    };
    let digit = |id: u32| digit_bounds(ink, &first.symbols[id as usize]);
    let center = &first.symbols[edge.parent as usize];
    if !matches!(center.label.as_str(), "g" | "y" | "9") {
        return false;
    }
    let (Some(a), Some(b), Some(c)) = (
        digit(prev.parent),
        row::whole(ink, center).and_then(|path| Node::new(path).ok()),
        digit(edge.child),
    ) else {
        return false;
    };
    same_height(a, b, c)
}

#[cfg(any(
    feature = "math-inline-digit",
    feature = "math-digit-run",
    feature = "math-open-y"
))]
fn same_height(a: Node, b: Node, c: Node) -> bool {
    let h = b.h();
    h > 0.
        && a.right < b.left
        && b.right < c.left
        && [a, c].iter().all(|d| {
            (0.8 * h..=1.25 * h).contains(&d.h())
                && (d.top - b.top).abs() <= 0.2 * h
                && (d.bottom - b.bottom).abs() <= 0.2 * h
                && b.gap(*d) <= h
        })
}

// Called only for an existing g → 9 alternative after descending_nine
// has already checked contact, area, descent depth and leftward travel.
#[cfg(feature = "math-digit-run")]
fn strong_run(ink: &Ink, first: &MathCandidate, i: usize) -> bool {
    let Some((left, right)) = neighbors(ink, first, i) else {
        return false;
    };
    let Some(path) = row::whole(ink, &first.symbols[i]) else {
        return false;
    };
    let Ok(center) = Node::new(path) else {
        return false;
    };
    let Some(bowl) = crate::bowl::detect(&path.points) else {
        return false;
    };
    let tail = &path.points[bowl.tip..];
    same_height(left, center, right)
        && tail.windows(2).all(|p| p[0].y <= p[1].y)
        && tail.last().is_some_and(|p| f64::from(p.x) < center.x())
}

pub(super) fn prefer(ink: &Ink, list: &mut [MathCandidate]) {
    let Some(first) = list.first() else { return };
    if !first.unassigned.is_empty() || !(3..=8).contains(&first.symbols.len()) {
        return;
    }
    #[cfg(feature = "math-inline-digit")]
    if let Some(rank) = list
        .iter()
        .take(16)
        .position(|other| inline_digit(ink, first, other))
    {
        list[rank].score = first.score;
        list[..=rank].rotate_right(1);
        return;
    }
    for i in 0..first.symbols.len() {
        let Some(want) = target(ink, first, i) else {
            continue;
        };
        let Some((rank, other)) = list.iter().take(16).enumerate().skip(1).find(|(_, c)| {
            c.score > 0.
                && c.unassigned.is_empty()
                && c.symbols.len() == first.symbols.len()
                && c.relations == first.relations
                && c.symbols[i].score > 0.
                && first
                    .symbols
                    .iter()
                    .zip(&c.symbols)
                    .enumerate()
                    .all(|(j, (a, b))| {
                        a.ink == b.ink && b.label == if i == j { want } else { a.label.as_str() }
                    })
        }) else {
            continue;
        };
        // Normally protect the leader when the alternative has weak support.
        // The extra option applies only to a runner-up between aligned digits.
        let weak = other.symbols[i].score < f64::from(crate::math_parse::COMBINED_FLOOR);
        #[cfg(feature = "math-digit-run")]
        let weak = weak
            && !(rank == 1
                && want == "9"
                && first.symbols[i].label == "g"
                && strong_run(ink, first, i));
        let slot = usize::from(weak);
        if rank > slot {
            list[rank].score = list[slot].score;
            list[slot..=rank].rotate_right(1);
        }
        return;
    }
}

#[cfg(any(feature = "math-open-y-rank", feature = "math-numerator-row"))]
fn aligned_digits(a: Node, c: Node) -> bool {
    let tolerance = 0.1 * a.h().min(c.h());
    (a.top - c.top).abs() <= tolerance && (a.bottom - c.bottom).abs() <= tolerance
}

// The first point must already be on the left of the open bowl.
// A right-to-left lead-in can be a partly written cap of a g.
#[cfg(feature = "math-open-y-rank")]
fn wide_open_start(points: &[crate::Point]) -> bool {
    let Some(bowl) = crate::bowl::detect(points) else {
        return false;
    };
    let tip = points[bowl.tip];
    let left = points[bowl.left].x;
    points[0].y < tip.y && points[0].x - left <= 0.1 * (tip.x - left)
}

// Restore one whole reading from a local symbol alternative. Require
// evidence from the open top, crossing descender and graph edges.
// The aggregate score is floored at the old second score for ranking.
#[cfg(feature = "math-open-y")]
pub(super) fn offer_open_y(ink: &Ink, n: usize, list: &mut Vec<MathCandidate>) {
    let Some(first) = list.first() else { return };
    if list.len() >= n.min(16)
        || !first.unassigned.is_empty()
        || !(3..=8).contains(&first.symbols.len())
        || first.score <= 0.
    {
        return;
    }
    for (i, symbol) in first.symbols.iter().enumerate() {
        if symbol.label != "g" {
            continue;
        }
        let Some(y) = symbol
            .alternatives
            .iter()
            .find(|alt| alt.label == "y" && alt.score > 0. && alt.score <= symbol.score)
        else {
            continue;
        };
        let (Some((a, c)), Some(path)) = (neighbors(ink, first, i), row::whole(ink, symbol)) else {
            continue;
        };
        if !Node::new(path).is_ok_and(|b| same_height(a, b, c)) {
            continue;
        }
        let Some(evidence) = upper_bowl::loop_evidence(&path.points) else {
            continue;
        };
        if !crate::bowl::supports(evidence, 'y') {
            continue;
        }
        let mut next = first.clone();
        let replacement = &mut next.symbols[i];
        replacement.label.clone_from(&y.label);
        replacement.score = y.score;
        replacement
            .alternatives
            .retain(|a| a.label != "y" && a.score <= y.score);
        if !render_unique(&mut next, list) {
            continue;
        }
        #[cfg(feature = "math-open-y-rank")]
        if aligned_digits(a, c) && evidence.gap > 1. && wide_open_start(&path.points) {
            list.insert(0, next);
            return;
        }
        next.score =
            (first.score * (y.score / symbol.score)).max(list.get(1).map_or(0., |c| c.score));
        list.insert(1, next);
        return;
    }
}

// Check both edits against the leading interpretation before exposing
// the candidate. Keep the two projections consistent with the graph.
#[cfg(any(feature = "math-open-y", feature = "math-numerator-row"))]
fn render_unique(next: &mut MathCandidate, list: &[MathCandidate]) -> bool {
    use crate::math_parse::candidate_graph;
    use crate::math_structure::{syntax_violations, violations};

    let original = candidate_graph(&list[0]);
    let graph = candidate_graph(next);
    if graph.validate().is_err()
        || violations(&graph) > violations(&original)
        || syntax_violations(&graph) > syntax_violations(&original)
    {
        return false;
    }
    let (Ok(latex), Ok(mathml)) = (graph.canonical_latex(), graph.mathml()) else {
        return false;
    };
    if list.iter().any(|c| c.latex == latex) {
        return false;
    }
    next.latex = latex;
    next.mathml = mathml;
    true
}

// A terminal digit can be attached below a descender even though the
// digits flanking the center share a baseline. Require an actual numerator and
// a bar spanning all three centers before constructing a missing graph.
#[cfg(feature = "math-numerator-row")]
fn aligned_numerator(ink: &Ink, first: &MathCandidate, edge: crate::math::MathRelation) -> bool {
    let incoming = |child, relation| {
        first
            .relations
            .iter()
            .find(|e| e.child == child && e.relation == relation)
            .map(|e| e.parent)
    };
    let Some(left) = incoming(edge.parent, Relation::Right) else {
        return false;
    };
    let Some(bar) = incoming(left, Relation::Above) else {
        return false;
    };
    let symbol = |id: u32| &first.symbols[id as usize];
    if symbol(bar).label != "-"
        || !first
            .relations
            .iter()
            .any(|e| e.parent == bar && e.relation == Relation::Below)
        || symbol(left).score < 0.5
        || symbol(edge.child).score < 0.5
    {
        return false;
    }
    let bounds = |id| Node::new(row::whole(ink, symbol(id))?).ok();
    let (Some(a), Some(b), Some(c), Some(line)) = (
        bounds(left),
        bounds(edge.parent),
        bounds(edge.child),
        bounds(bar),
    ) else {
        return false;
    };
    aligned_digits(a, c)
        && line.flat()
        && line.left <= a.x()
        && c.x() <= line.right
        && a.bottom.max(b.bottom).max(c.bottom) < line.top
}

#[cfg(feature = "math-numerator-row")]
pub(super) fn numerator_row(ink: &Ink, n: usize, list: &mut Vec<MathCandidate>) {
    let Some(first) = list.first() else { return };
    if list.len() >= n.min(16)
        || !first.unassigned.is_empty()
        || !(5..=8).contains(&first.symbols.len())
        || first.score <= 0.
    {
        return;
    }
    for (i, &edge) in first.relations.iter().enumerate() {
        if edge.relation != Relation::Sub || !aligned_numerator(ink, first, edge) {
            continue;
        }
        let mut next = first.clone();
        next.relations[i].relation = Relation::Right;
        if inline_digit(ink, first, &next) && render_unique(&mut next, list) {
            list.insert(0, next);
            return;
        }
    }
}

// A partial upper cap makes g plausible even when the best graph
// joined two strokes as a function name. Only borrow an entire graph
// with that label. Never change its strokes, digits or fraction scope.
#[cfg(feature = "math-cap-row")]
pub(super) fn cap_row(ink: &Ink, n: usize, list: &mut Vec<MathCandidate>) {
    if list.len() >= n.min(16) || list.first().is_none_or(|c| !c.unassigned.is_empty()) {
        return;
    }
    for donor in list.iter().take(3) {
        if !donor.unassigned.is_empty() || !(3..=8).contains(&donor.symbols.len()) {
            continue;
        }
        for (i, &edge) in donor.relations.iter().enumerate() {
            if edge.relation != Relation::Sub {
                continue;
            }
            let center = &donor.symbols[edge.parent as usize];
            if center.label != "g" || center.score <= 0. {
                continue;
            }
            let mut next = donor.clone();
            next.relations[i].relation = Relation::Right;
            if !inline_digit(ink, donor, &next) {
                continue;
            }
            let symbol = |j: u32| &donor.symbols[j as usize];
            let Some(left) = donor.relations.iter().find(|r| r.child == edge.parent) else {
                continue;
            };
            let Some((a, c)) = neighbors(ink, &next, edge.parent as usize) else {
                continue;
            };
            if !aligned_digits(a, c)
                || symbol(left.parent).score < 0.5
                || symbol(edge.child).score < 0.5
                || (donor.symbols.len() != 3 && !aligned_numerator(ink, donor, edge))
            {
                continue;
            }
            let Some(path) = row::whole(ink, center) else {
                continue;
            };
            let p = &path.points;
            let Some(bowl) = crate::bowl::detect(p) else {
                continue;
            };
            let left_x = p[bowl.left].x;
            if p[0].x - left_x < 0.25 * (p[bowl.tip].x - left_x)
                || p[0].y > p[bowl.bottom].y
                || !upper_bowl::loop_evidence(p).is_some_and(|e| !e.contact)
                || !render_unique(&mut next, list)
            {
                continue;
            }
            next.score = list.get(1).unwrap_or(donor).score;
            list.insert(1, next);
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "math-cap-row")]
    fn capped() -> (Ink, Vec<MathCandidate>) {
        let (mut ink, mut list) = sample(false, true, false);
        ink.strokes[1].points[0].x = 0.8;
        list[0].relations[1].relation = Relation::Sub;
        list.truncate(2);
        list[1].symbols[1].label = "g".into();
        list[1].relations[1].relation = Relation::Sub;
        list[1].symbols[0].score = 0.8;
        list[1].symbols[2].score = 0.8;
        list[0].symbols[1].label = "y".into();
        (ink, list)
    }

    #[cfg(feature = "math-cap-row")]
    #[test]
    fn capped_row_recovers_one_edge_from_a_runner_up() {
        let (ink, mut list) = capped();
        let original = list.clone();
        cap_row(&ink, 16, &mut list);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0], original[0]);
        assert_eq!(list[2], original[1]);
        assert_eq!(list[1].symbols, original[1].symbols);
        assert_eq!(list[1].relations[1].relation, Relation::Right);
        assert_eq!(list[1].latex, "6 g 0");
        assert!(!list[1].mathml.contains("msub"));
        let once = list.clone();
        cap_row(&ink, 16, &mut list);
        assert_eq!(list, once);
    }

    #[cfg(feature = "math-cap-row")]
    #[test]
    fn capped_row_protects_true_scripts_open_and_closed_starts_and_full_lists() {
        for case in 0..8 {
            let (mut ink, mut list) = capped();
            match case {
                0 => ink.strokes[1].points[0].x = 0.,
                1 => ink.strokes[1].points[0].x = 2.,
                2 => ink.strokes[1].points[0].x = 0.4,
                3 => ink.strokes[2].points[0].y += 2.,
                4 => list[1].symbols[0].score = 0.49,
                5 => list[1].symbols[1].ink[0].end -= 1,
                6 => list[1].relations[1].relation = Relation::Sup,
                _ => {}
            }
            let original = list.clone();
            cap_row(&ink, if case == 7 { 2 } else { 16 }, &mut list);
            assert_eq!(list, original, "case {case}");
        }
    }

    use super::*;
    use crate::math::MathRelation;
    use crate::{InkRange, Point, Stroke};

    fn sample(power: bool, looped: bool, open: bool) -> (Ink, Vec<MathCandidate>) {
        let path = |p: &[(f32, f32)]| Stroke {
            points: p.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        };
        let mut body = vec![(2., 0.), (0., 0.), (0., 1.), (1., 2.), (2., 0.), (2., 3.)];
        if open {
            body.remove(0);
        }
        if looped {
            body.extend([(1., 4.5), (0., 3.75), (3., 2.25)]);
        } else {
            body.extend([(1.8, 4.), (0.5, 4.5)]);
        }
        let strokes = if power {
            vec![
                path(&body),
                path(&[(4., -2.), (5., -2.)]),
                path(&[(6., -3.), (6., -1.)]),
            ]
        } else {
            vec![
                path(&[(-2., 0.), (-1., 4.)]),
                path(&body),
                path(&[(4., 0.), (5., 4.)]),
            ]
        };
        let reading = |label: &str, score: f64| {
            let labels = if power {
                [label, "-", "1"]
            } else {
                ["6", label, "0"]
            };
            MathCandidate {
                score,
                unassigned: vec![],
                latex: labels.join(""),
                mathml: String::new(),
                symbols: labels
                    .iter()
                    .enumerate()
                    .map(|(i, l)| MathSymbol {
                        label: l.to_string(),
                        score,
                        alternatives: vec![],
                        ink: vec![InkRange {
                            stroke: i as u32,
                            start: 0,
                            end: strokes[i].points.len() as u32,
                        }],
                    })
                    .collect(),
                relations: vec![
                    MathRelation {
                        parent: 0,
                        child: 1,
                        relation: if power {
                            Relation::Sup
                        } else {
                            Relation::Right
                        },
                    },
                    MathRelation {
                        parent: 1,
                        child: 2,
                        relation: Relation::Right,
                    },
                ],
            }
        };
        let list = vec![reading("g", 0.9), reading("y", 0.4), reading("9", 0.1)];
        (Ink { strokes }, list)
    }

    #[test]
    fn descending_nine_requires_context_and_preserves_a_weak_leader() {
        for power in [true, false] {
            let (ink, mut list) = sample(power, false, false);
            let k = usize::from(!power);
            let mut weak = list.clone();
            weak[2].symbols[k].score = 0.001;
            let original = weak.clone();
            prefer(&ink, &mut weak);
            assert_eq!(weak[0], original[0]);
            assert_eq!(weak[1].symbols, original[2].symbols);
            assert_eq!(weak[2], original[1]);
            assert_eq!(weak[1].score, weak[2].score);
            prefer(&ink, &mut list);
            assert_eq!(list[0].symbols[k].label, "9");
            let once = list.clone();
            prefer(&ink, &mut list);
            assert_eq!(list, once);
        }
    }

    #[test]
    fn contact_and_opening_disambiguate_only_matching_powers() {
        for open in [true, false] {
            let (ink, mut list) = sample(true, true, open);
            if !open {
                list.swap(0, 1);
                list[0].score = 0.95;
            }
            prefer(&ink, &mut list);
            assert_eq!(list[0].symbols[0].label, if open { "y" } else { "g" });
        }
    }

    #[test]
    fn protect_layout_scope_ranges_and_open_or_hooked_stems() {
        for case in 0..10 {
            let power = case < 4;
            let (mut ink, mut list) = sample(power, case == 9, case == 8);
            match case {
                0 => {
                    for c in &mut list {
                        c.relations[0].relation = Relation::Sub;
                    }
                }
                1 => {
                    for s in &mut ink.strokes[1..] {
                        for p in &mut s.points {
                            p.y += 4.;
                        }
                    }
                }
                2 => list[2].symbols[1].label = "+".into(),
                3 => list[2].symbols[0].ink[0].start = 1,
                4 => {
                    for c in &mut list {
                        c.symbols[2].label = "x".into();
                    }
                }
                5 => {
                    for c in &mut list {
                        c.relations[1].relation = Relation::Sup;
                    }
                }
                6 => {
                    for p in &mut ink.strokes[2].points {
                        p.y += 4.;
                    }
                }
                7 => list[2].score = 0.,
                _ => (),
            }
            let old = list.clone();
            prefer(&ink, &mut list);
            assert_eq!(list, old, "case {case}");
        }
    }

    #[cfg(feature = "math-inline-digit")]
    fn subscript() -> (Ink, Vec<MathCandidate>) {
        let (ink, mut list) = sample(false, true, true);
        let mut row = list[1].clone();
        row.score = 0.1;
        list[1].relations[1].relation = Relation::Sub;
        list[1].score = 0.8;
        list[0].score = 0.2;
        (ink, vec![list[1].clone(), list[0].clone(), row])
    }

    #[cfg(feature = "math-inline-digit")]
    #[test]
    fn inline_digit_keeps_the_other_graphs_in_order() {
        let (ink, mut list) = subscript();
        list[2].relations.reverse();
        let mut expected = list.clone();
        expected[2].score = expected[0].score;
        expected.rotate_right(1);
        prefer(&ink, &mut list);
        assert_eq!(list, expected);
    }

    #[cfg(feature = "math-inline-digit")]
    #[test]
    fn inline_digit_protects_real_scripts_and_unrelated_edits() {
        for case in 0..12 {
            let (mut ink, mut list) = subscript();
            match case {
                0 => ink.strokes[2].points[0].y = 2.,
                1 => ink.strokes[2].points[1].y = 6.,
                2 => ink.strokes[2].points[0].x = 2.,
                3 => list[0].relations[1].relation = Relation::Sup,
                4 => list[2].symbols[2].label = "1".into(),
                5 => list[2].symbols[1].ink[0].end -= 1,
                6 => list[2].relations[0].relation = Relation::Above,
                7 => list[2].score = 0.,
                8 => {
                    for c in &mut list {
                        c.symbols[0].label = "z".into();
                    }
                }
                9 => {
                    for c in &mut list {
                        c.symbols[1].label = "a".into();
                    }
                }
                10 => {
                    for p in &mut ink.strokes[2].points {
                        p.x += 8.;
                    }
                }
                _ => {
                    for p in &mut ink.strokes[2].points {
                        p.y += 1.5;
                    }
                }
            }
            let old = list.clone();
            prefer(&ink, &mut list);
            assert_eq!(list, old, "case {case}");
        }
    }

    #[cfg(feature = "math-digit-run")]
    #[test]
    fn digit_run_only_overrides_a_weak_second_nine_with_strong_geometry() {
        for case in 0..10 {
            let (mut ink, mut list) = sample(false, false, false);
            list.remove(1);
            list[1].symbols[1].score = 0.0001;
            match case {
                0 => (),
                1 => ink.strokes[1].points.last_mut().unwrap().y = 3.9,
                2 => ink.strokes[1].points.last_mut().unwrap().x = 1.2,
                3 => ink.strokes[2].points[0].y = 1.,
                4 => {
                    for c in &mut list {
                        c.symbols[0].label = "x".into();
                    }
                }
                5 => list[1].symbols[0].label = "1".into(),
                6 => {
                    for c in &mut list {
                        c.relations[1].relation = Relation::Sub;
                    }
                }
                7 => list[0].symbols[1].label = "y".into(),
                8 => list[1].symbols[1].ink[0].end -= 1,
                _ => ink.strokes[2].points[0].x = 2.,
            }
            let old = list.clone();
            prefer(&ink, &mut list);
            if case == 0 {
                assert_eq!(list[0].symbols[1].label, "9");
                assert_eq!(list[1], old[0]);
                assert_eq!(list[0].score, old[0].score);
                assert_eq!(list[0].symbols, old[1].symbols);
            } else {
                assert_eq!(list, old, "case {case}");
            }
        }
    }

    #[cfg(feature = "math-open-y")]
    #[test]
    fn open_y_reuses_the_local_score_and_preserves_every_original() {
        let (ink, mut list) = sample(false, true, true);
        list.remove(1);
        list[0].symbols[1].alternatives = vec![
            crate::math::MathAlternative {
                label: "=".into(),
                score: 0.02,
            },
            crate::math::MathAlternative {
                label: "y".into(),
                score: 0.001,
            },
        ];
        let before = list.clone();
        offer_open_y(&ink, 16, &mut list);
        assert_eq!(list.len(), 3);
        assert_eq!(list[1].latex, "6 y 0");
        assert!(list[1].mathml.contains(">y</mi>"));
        assert_eq!(list[1].relations, before[0].relations);
        assert_eq!(list[1].symbols[1].ink, before[0].symbols[1].ink);
        assert_eq!(list[1].symbols[1].score, 0.001);
        assert!(list[1].symbols[1].alternatives.is_empty());
        assert_eq!(list[1].score, list[2].score);
        offer_open_y(&ink, 16, &mut list);
        list.remove(1);
        assert_eq!(list, before);
    }

    #[cfg(feature = "math-open-y")]
    #[test]
    fn open_y_needs_the_entire_context_and_a_spare_slot() {
        for case in 0..12 {
            let (mut ink, mut list) = sample(false, case != 0, case != 1);
            list.remove(1);
            let first = &mut list[0];
            first.symbols[1]
                .alternatives
                .push(crate::math::MathAlternative {
                    label: "y".into(),
                    score: 0.001,
                });
            match case {
                0..=2 => (),
                3 => first.symbols[1].alternatives.clear(),
                4 => first.symbols[1].alternatives[0].score = 0.,
                5 => first.symbols[1].ink[0].start = 1,
                6 => first.relations[1].relation = Relation::Sub,
                7 => first.symbols[0].label = "x".into(),
                8 => ink.strokes[2].points[0].y = 2.,
                9 => first.symbols[1].label = "9".into(),
                10 => first.unassigned = first.symbols[0].ink.clone(),
                _ => list.resize(16, list[0].clone()),
            }
            let old = list.clone();
            offer_open_y(&ink, if case == 2 { 2 } else { 32 }, &mut list);
            assert_eq!(list, old, "case {case}");
        }
    }

    #[cfg(feature = "math-numerator-row")]
    fn fraction() -> (Ink, Vec<MathCandidate>) {
        let (mut ink, mut list) = sample(false, true, true);
        let mut top = list.remove(1);
        top.symbols[0].score = 0.9;
        top.symbols[2].score = 0.9;
        top.relations[1].relation = Relation::Sub;
        for (label, a, b) in [("-", (-3., 6.), (6., 6.)), ("1", (1., 7.), (1., 10.))] {
            let stroke = ink.strokes.len() as u32;
            ink.strokes.push(Stroke {
                points: vec![Point::new(a.0, a.1), Point::new(b.0, b.1)],
            });
            top.symbols.push(MathSymbol {
                label: label.into(),
                score: 0.9,
                alternatives: vec![],
                ink: vec![InkRange {
                    stroke,
                    start: 0,
                    end: 2,
                }],
            });
        }
        top.relations.extend([
            MathRelation {
                parent: 3,
                child: 0,
                relation: Relation::Above,
            },
            MathRelation {
                parent: 3,
                child: 4,
                relation: Relation::Below,
            },
        ]);
        (ink, vec![top])
    }

    #[cfg(feature = "math-numerator-row")]
    #[test]
    fn numerator_row_changes_only_one_edge_and_preserves_the_original() {
        let (ink, mut list) = fraction();
        let original = list[0].clone();
        numerator_row(&ink, 16, &mut list);
        assert_eq!(list.len(), 2);
        assert_eq!(list[1], original);
        assert_eq!(list[0].latex, "\\frac { 6 y 0 } { 1 }");
        assert!(!list[0].mathml.contains("msub"));
        assert_eq!(list[0].symbols, original.symbols);
        assert_eq!(list[0].score, original.score);
        let mut expected = original.relations.clone();
        expected[1].relation = Relation::Right;
        assert_eq!(list[0].relations, expected);
        list.swap(0, 1);
        let before = list.clone();
        numerator_row(&ink, 16, &mut list);
        assert_eq!(list, before);
    }

    #[cfg(feature = "math-numerator-row")]
    #[test]
    fn numerator_row_abstains_on_scripts_incomplete_graphs_and_weak_digits() {
        for case in 0..15 {
            let (mut ink, mut list) = fraction();
            let top = &mut list[0];
            match case {
                0 => top.relations[1].relation = Relation::Sup,
                1 => top.relations[2].relation = Relation::Below,
                2 => top.symbols[3].label = "x".into(),
                3 => ink.strokes[3].points[1].x = 3.,
                4 => ink.strokes[3].points[1].y = 4.,
                5 => ink.strokes[2].points[0].y = 1.8,
                6 => {
                    for p in &mut ink.strokes[2].points {
                        p.y += 0.6;
                    }
                }
                7 => top.symbols[0].score = 0.49,
                8 => top.symbols[2].score = 0.49,
                9 => top.symbols[1].label = "x".into(),
                10 => top.symbols[2].ink[0].end = 1,
                11 => top.unassigned = top.symbols[2].ink.clone(),
                12 => list.resize(16, list[0].clone()),
                13 => {
                    for p in &mut ink.strokes[3].points {
                        p.y -= 2.;
                    }
                }
                _ => top.relations[3].relation = Relation::Right,
            }
            let before = list.clone();
            numerator_row(&ink, 16, &mut list);
            assert_eq!(list, before, "case {case}");
        }
    }

    #[cfg(feature = "math-open-y-rank")]
    #[test]
    fn open_rank_needs_a_wide_gap_and_no_incoming_cap() {
        for case in 0..6 {
            let (mut ink, mut list) = sample(false, true, true);
            let path = &mut ink.strokes[1].points;
            path[3].y = 0.5;
            match case {
                0 => (),
                1 => path[3].y = 0.,
                2 => path.insert(0, Point::new(0.5, 0.)),
                3 => path[3].x = 1.4,
                _ => (),
            }
            list.remove(1);
            list[0].symbols[1].ink[0].end = path.len() as u32;
            if case >= 4 {
                let digit = if case == 4 { 2 } else { 0 };
                for p in &mut ink.strokes[digit].points {
                    p.y += 0.6;
                }
            }
            list[0].symbols[1]
                .alternatives
                .push(crate::math::MathAlternative {
                    label: "y".into(),
                    score: 0.001,
                });
            let old = list.clone();
            offer_open_y(&ink, 16, &mut list);
            let slot = usize::from(case != 0);
            assert_eq!(list.len(), 3, "case {case}");
            assert_eq!(list[slot].symbols[1].label, "y", "case {case}");
            assert_eq!(list[slot].score, old[slot].score);
            assert_eq!(list[slot].symbols[1].score, 0.001);
            list.remove(slot);
            assert_eq!(list, old);
        }
    }
}
