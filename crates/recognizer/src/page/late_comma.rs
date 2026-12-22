//! A delayed comma can be grouped with the closing parenthesis. Try one
//! alternate capture order, requiring the same glyphs on every other stroke.
use super::Node;
use crate::math::{MathCandidate, MathSymbol};
use crate::{Ink, InkRange, Point, Stroke};
use inkcommons_math::Relation;

fn row(c: &MathCandidate) -> bool {
    c.unassigned.is_empty()
        && c.relations.len() + 1 == c.symbols.len()
        && c.relations
            .iter()
            .all(|e| e.relation == Relation::Right && e.child == e.parent + 1)
}

fn digit(symbols: &[MathSymbol], start: usize) -> Option<usize> {
    let i = start + usize::from(symbols.get(start)?.label == "-");
    matches!(symbols.get(i)?.label.as_bytes(), [b'0'..=b'9']).then_some(i)
}

struct Replay<'a> {
    at: usize,
    slot: usize,
    kept: &'a [MathSymbol],
    fence: &'a InkRange,
    mark: &'a InkRange,
}

// Only a named pair of signed single digits with one low hooked mark.
// A dot, horizontal dash or raised punctuation cannot start a replay.
fn insertion<'a>(ink: &Ink, c: &'a MathCandidate) -> Option<Replay<'a>> {
    let s = &c.symbols;
    if !(5..=7).contains(&s.len())
        || !row(c)
        || !matches!(s[0].label.as_bytes(), [b'A'..=b'Z'])
        || s[1].label != "("
    {
        return None;
    }
    let left = digit(s, 2)?;
    let right = digit(s, left + 1)?;
    let close = s.last()?;
    if right + 2 != s.len() || close.label != ")" {
        return None;
    }
    let [fence, mark] = close.ink.as_slice() else {
        return None;
    };
    let last = ink.strokes.len() - 1;
    if mark.stroke as usize != last || fence.stroke as usize != last - 1 {
        return None;
    }
    let body = |i: usize| {
        let [range] = s[i].ink.as_slice() else {
            return None;
        };
        let stroke = ink.strokes.get(range.stroke as usize)?;
        Some((range.stroke as usize, Node::new(stroke).ok()?))
    };
    let (a, first) = body(left)?;
    let (b, second) = body(right)?;
    let stroke = ink.strokes.last()?;
    if a >= b
        || b >= last - 1
        || !hook(first, second, stroke)
        || !detached(
            &ink.strokes[a],
            &ink.strokes[b],
            stroke,
            first.h().min(second.h()),
        )
    {
        return None;
    }
    Some(Replay {
        at: a + 1,
        slot: left + 1,
        kept: &s[..right + 1],
        fence,
        mark,
    })
}

// A script can absorb the second digit, or a fraction can assign the
// closing fence to its numerator and the late comma to its denominator.
// Only consider these two attachments in an independently verified frame.
#[cfg(feature = "math-comma-layout")]
fn layout<'a>(ink: &Ink, c: &'a MathCandidate) -> Option<Replay<'a>> {
    use Relation::{Above, Below, Right, Sup};
    let s = &c.symbols;
    if !(5..=8).contains(&s.len())
        || !c.unassigned.is_empty()
        || c.relations.len() + 1 != s.len()
        || !matches!(s[0].label.as_bytes(), [b'A'..=b'Z'])
        || s[1].label != "("
    {
        return None;
    }
    let left = digit(s, 2)?;
    let right = digit(s, left + 1)?;
    let close = s.get(right + 1)?;
    if close.label != ")" || s[..=right + 1].iter().any(|sym| sym.score < 0.8) {
        return None;
    }
    let (fence, mark) = match &s[right + 1..] {
        [end] if right == left + 1 && end.ink.len() == 2 => (&end.ink[0], &end.ink[1]),
        [end, comma] if right == left + 2 && comma.label == "," => {
            (end.ink.first()?, comma.ink.first()?)
        }
        _ => return None,
    };
    for child in 1..s.len() {
        let (parent, relation) = match child {
            j if j == right && right == left + 1 => (left, Sup),
            j if j == right + 1 && right == left + 1 => (left, Right),
            j if j == right => (right - 1, Above),
            j if j == right + 2 => (right - 1, Below),
            _ => (child - 1, Right),
        };
        if !c.relations.iter().any(|e| {
            e.parent as usize == parent && e.child as usize == child && e.relation == relation
        }) {
            return None;
        }
    }
    // The label may span multiple strokes. Every other glyph owns one
    // complete stroke, except for a fence that also owns the final hook.
    let open = s[0].ink.len();
    if !(1..=4).contains(&open)
        || ink.strokes.len() != open + right + 2
        || s[1..]
            .iter()
            .enumerate()
            .any(|(i, sym)| sym.ink.len() != 1 + usize::from(i == right && right == left + 1))
    {
        return None;
    }
    for (i, range) in s.iter().flat_map(|sym| &sym.ink).enumerate() {
        if range.stroke as usize != i
            || range.start != 0
            || range.end as usize != ink.strokes[i].points.len()
        {
            return None;
        }
    }
    let first = open + left - 1;
    super::formula::coordinates::aligned_pair(ink, open, first)?;
    Some(Replay {
        at: first + 1,
        slot: left + 1,
        kept: &s[..=right],
        fence,
        mark,
    })
}

fn straddles(a: Point, b: Point, p: Point, q: Point) -> bool {
    let (x, y) = (f64::from(a.x), f64::from(a.y));
    let (dx, dy) = (f64::from(b.x) - x, f64::from(b.y) - y);
    let side = |r: Point| dx * (f64::from(r.y) - y) - dy * (f64::from(r.x) - x);
    side(p) * side(q) < 0.
}

fn distance2(p: Point, a: Point, b: Point) -> f64 {
    let (x, y) = (f64::from(a.x), f64::from(a.y));
    let (dx, dy) = (f64::from(b.x) - x, f64::from(b.y) - y);
    let (u, v) = (f64::from(p.x) - x, f64::from(p.y) - y);
    let length2 = dx * dx + dy * dy;
    let t = if length2 > 0. {
        ((u * dx + v * dy) / length2).clamp(0., 1.)
    } else {
        0.
    };
    (u - t * dx).powi(2) + (v - t * dy).powi(2)
}

// Abstain on dense paths to bound the number of segment pairs per proposal.
// Never subsample a stroke since skipping a bend can hide contact.
pub(super) fn detached(a: &Stroke, b: &Stroke, mark: &Stroke, height: f64) -> bool {
    const MAX_PAIRS: usize = 8192;
    let left = a.points.windows(2);
    let right = b.points.windows(2);
    let hook = mark.points.windows(2);
    let count = left.len().saturating_add(right.len());
    if hook.len().saturating_mul(count) > MAX_PAIRS
        || mark.points.len() < 2
        || a.points.len() < 2
        || b.points.len() < 2
    {
        return false;
    }
    let clearance2 = (0.02 * height).powi(2);
    for digit in left.chain(right) {
        let (p, q) = (digit[0], digit[1]);
        for segment in hook.clone() {
            let (r, s) = (segment[0], segment[1]);
            // Outside a proper crossing, one closest point is an endpoint.
            // Test both directions for contacts, overlaps and repeated points.
            if (straddles(p, q, r, s) && straddles(r, s, p, q))
                || distance2(p, r, s) <= clearance2
                || distance2(q, r, s) <= clearance2
                || distance2(r, p, q) <= clearance2
                || distance2(s, p, q) <= clearance2
            {
                return false;
            }
        }
    }
    true
}

pub(super) fn hook(first: Node, second: Node, stroke: &Stroke) -> bool {
    let (Some(start), Some(end), Ok(tail)) = (
        stroke.points.first(),
        stroke.points.last(),
        Node::new(stroke),
    ) else {
        return false;
    };
    let h = first.h().min(second.h());
    h > 0.
        && (first.bottom - second.bottom).abs() <= 0.25 * h
        && (0.07 * h..=0.35 * h).contains(&tail.w())
        && (0.09 * h..=0.35 * h).contains(&tail.h())
        && tail.x() > first.x()
        && tail.right < second.x()
        && (tail.y() - first.bottom).abs() <= 0.2 * h
        && f64::from(start.x) - f64::from(end.x) >= 0.03 * h
        && f64::from(end.y) - f64::from(start.y) >= 0.07 * h
        && f64::from(start.y) > tail.top
}

pub(super) fn recover(
    ink: &Ink,
    strokes: &[u32],
    n: usize,
    list: &mut Vec<MathCandidate>,
    decode: impl FnOnce(&[u32]) -> Option<MathCandidate>,
) {
    if !(6..=11).contains(&strokes.len()) || list.len() >= n.min(16) {
        return;
    }
    let Some(best) = list.first() else { return };
    let plan = insertion(ink, best);
    #[cfg(feature = "math-comma-layout")]
    let plan = plan.or_else(|| layout(ink, best));
    let Some(Replay {
        at,
        slot,
        kept,
        fence,
        mark,
    }) = plan
    else {
        return;
    };
    let mut order = strokes.to_vec();
    order[at..].rotate_right(1);
    let Some(mut found) = decode(&order) else {
        return;
    };
    if found.score <= best.score
        || !row(&found)
        || found.symbols.len() != kept.len() + 2
        || list.iter().any(|old| old.latex == found.latex)
    {
        return;
    }
    // The alternate order contains page IDs. Candidate ranges instead
    // use local ordinals, which must be restored before comparing ownership.
    let last = (strokes.len() - 1) as u32;
    for r in found.symbols.iter_mut().flat_map(|s| &mut s.ink) {
        if r.stroke == at as u32 {
            r.stroke = last;
        } else if r.stroke > at as u32 {
            r.stroke -= 1;
        }
    }
    let comma = &found.symbols[slot];
    let closing = found.symbols.last().unwrap();
    if comma.label != ","
        || comma.score < 0.8
        || comma.ink.as_slice() != std::slice::from_ref(mark)
        || closing.label != ")"
        || closing.score < 0.8
        || closing.ink.as_slice() != std::slice::from_ref(fence)
    {
        return;
    }
    for (i, old) in kept.iter().enumerate() {
        let new = &found.symbols[i + usize::from(i >= slot)];
        if new.label != old.label || new.ink != old.ink {
            return;
        }
    }
    list.insert(0, found);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{math::MathRelation, InkRange, Point, Stroke};
    use inkcommons_math::LabelGraph;

    fn sample() -> Ink {
        let path = |points: &[(f32, f32)]| Stroke {
            points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        };
        Ink {
            strokes: vec![
                path(&[(0., 0.), (4., 20.)]),
                path(&[(10., 0.), (8., 10.), (10., 20.)]),
                path(&[(14., 0.), (22., 20.)]),
                path(&[(27., 12.), (33., 12.)]),
                path(&[(36., 0.), (40., 20.)]),
                path(&[(42., 0.), (45., 8.), (44., 15.), (42., 20.)]),
                path(&[(23., 20.), (24., 19.), (21., 23.)]),
            ],
        }
    }

    fn reading(replay: bool) -> MathCandidate {
        let text = if replay { "A(2,-1)" } else { "A(2-1)" };
        let ids = if replay {
            [0, 1, 2, 6, 3, 4, 5]
        } else {
            [0, 1, 2, 3, 4, 5, 6]
        };
        candidate(&sample(), text, &ids, replay)
    }

    fn candidate(ink: &Ink, text: &str, ids: &[usize], replay: bool) -> MathCandidate {
        let graph = LabelGraph::from_latex(text).unwrap();
        let range = |i: usize| InkRange {
            stroke: i as u32,
            start: 0,
            end: ink.strokes[ids[i]].points.len() as u32,
        };
        let symbols = graph
            .symbols
            .iter()
            .enumerate()
            .map(|(i, s)| MathSymbol {
                label: s.symbol.latex().into(),
                score: 0.99,
                alternatives: vec![],
                ink: if i + 1 == graph.symbols.len() && ids.len() == i + 2 {
                    vec![range(i), range(i + 1)]
                } else {
                    vec![range(i)]
                },
            })
            .collect();
        MathCandidate {
            symbols,
            score: if replay { 0.6 } else { 0.5 },
            unassigned: vec![],
            relations: graph
                .edges
                .iter()
                .map(|e| MathRelation {
                    parent: e.parent as u32,
                    child: e.child as u32,
                    relation: e.relation,
                })
                .collect(),
            latex: graph.canonical_latex().unwrap(),
            mathml: graph.mathml().unwrap(),
        }
    }

    const IDS: &[u32] = &[1, 4, 9, 10, 14, 17, 22];

    #[cfg(feature = "math-comma-layout")]
    #[test]
    fn a_script_or_stack_needs_a_full_aligned_pair_and_the_original_ink() {
        for stack in [false, true] {
            let mut ink = sample();
            let (text, answer) = if stack {
                (r"A(2\frac{1)}{,}", "A(2,-1)")
            } else {
                ink.strokes.remove(3);
                ("A(2^1)", "A(2,1)")
            };
            let n = ink.strokes.len();
            let mut order: Vec<_> = (0..n).collect();
            let old = candidate(&ink, text, &order, false);
            order[3..].rotate_right(1);
            let replay = candidate(&ink, answer, &order, true);
            let ids = &IDS[..n];
            let mut list = vec![old.clone()];
            recover(&ink, ids, 16, &mut list, |p| {
                assert_eq!(p, order.iter().map(|&i| ids[i]).collect::<Vec<_>>());
                Some(replay.clone())
            });
            assert_eq!(list.len(), 2);
            assert_eq!(list[1], old);
            for (symbol, &ordinal) in list[0].symbols.iter().zip(&order) {
                assert_eq!(symbol.ink.len(), 1);
                assert_eq!(symbol.ink[0].stroke as usize, ordinal);
                assert_eq!(
                    symbol.ink[0].end as usize,
                    ink.strokes[ordinal].points.len()
                );
            }
            for case in 0..7 {
                let mut other = ink.clone();
                let mut c = old.clone();
                match case {
                    0 => other.strokes[n - 3]
                        .points
                        .iter_mut()
                        .for_each(|p| p.y -= 4.),
                    1 => other.strokes[n - 2]
                        .points
                        .iter_mut()
                        .for_each(|p| p.x = 42.),
                    2 => other.strokes[1].points[1].x = 12.,
                    3 => c.relations[0].relation = Relation::Sub,
                    4 => c.symbols[2].ink[0].start = 1,
                    5 => c.symbols[1].score = 0.3,
                    _ => other.strokes[n - 1].points.reverse(),
                }
                recover(&other, ids, 16, &mut vec![c], |_| {
                    panic!("unexpected replay {case}")
                });
            }
            let mut changed = replay;
            changed.symbols[4].ink[0].stroke = 0;
            let mut keep = vec![old.clone()];
            recover(&ink, ids, 16, &mut keep, |_| Some(changed));
            assert_eq!(keep, [old]);
        }
    }

    #[test]
    fn one_replay_uses_page_ids_and_returns_local_ranges() {
        let old = reading(false);
        let mut list = vec![old.clone()];
        recover(&sample(), IDS, 16, &mut list, |order| {
            assert_eq!(order, [1, 4, 9, 22, 10, 14, 17]);
            Some(reading(true))
        });
        assert_eq!(list.len(), 2);
        assert_eq!(list[1], old);
        let ranges: Vec<_> = list[0]
            .symbols
            .iter()
            .map(|s| (s.ink[0].stroke, s.ink[0].end))
            .collect();
        assert_eq!(
            ranges,
            [(0, 2), (1, 3), (2, 2), (6, 3), (3, 2), (4, 2), (5, 4)]
        );
    }

    #[test]
    fn a_flourish_at_a_digit_endpoint_or_mid_segment_is_not_a_comma() {
        let mut ink = sample();
        let (digits, tail) = ink.strokes.split_at_mut(6);
        for p in [
            Point::new(22., 20.),
            Point::new(18., 10.),
            Point::new(38., 10.),
        ] {
            tail[0].points[0] = p;
            assert!(!detached(&digits[2], &digits[4], &tail[0], 20.));
        }
    }

    #[test]
    fn clearance_covers_both_segments_and_bounds_dense_ink() {
        let path = |points: &[(f32, f32)]| Stroke {
            points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        };
        let a = path(&[(0., 0.), (0., 10.)]);
        let b = path(&[(10., 0.), (10., 10.)]);
        let clear = |mark: &Stroke| detached(&a, &b, mark, 10.);
        assert!(!clear(&path(&[(-1., 8.), (1., 9.)])));
        assert!(!clear(&path(&[(9., 7.), (10., 8.), (9., 10.)])));
        assert!(!clear(&path(&[(0., 8.), (0., 9.)])));
        assert!(!clear(&path(&[(-1., 10.1), (1., 10.1)])));
        assert!(clear(&path(&[(-1., 10.3), (1., 10.3)])));
        let mut repeated = path(&[(5., 8.), (5., 8.), (4., 10.)]);
        assert!(clear(&repeated));
        repeated.points.resize(4098, Point::new(4., 10.));
        assert!(!clear(&repeated));
    }

    #[test]
    fn preserve_full_lists_and_reject_unrelated_edits() {
        let original = reading(false);
        let mut full = vec![original.clone(); 16];
        recover(&sample(), IDS, 16, &mut full, |_| panic!("full list"));
        let mut stray = sample();
        stray.strokes[6].points.reverse();
        recover(&stray, IDS, 16, &mut vec![original.clone()], |_| {
            panic!("reversed tail")
        });
        for k in 0..5 {
            let mut change = reading(true);
            match k {
                0 => change.symbols[2].label = "7".into(),
                1 => change.symbols[3].ink[0].end = 2,
                2 => change.symbols[3].score = 0.4,
                3 => change.relations[0].relation = Relation::Sup,
                _ => change.score = original.score,
            }
            let mut list = vec![original.clone()];
            recover(&sample(), IDS, 16, &mut list, |_| Some(change));
            assert_eq!(list, std::slice::from_ref(&original));
        }
    }
}
