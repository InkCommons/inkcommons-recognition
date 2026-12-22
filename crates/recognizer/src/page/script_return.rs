//! Offer a signed script when a following plus and digit return to the row.
use super::Node;
use crate::math::{MathCandidate, MathRelation};
use crate::Ink;
use inkcommons_math::Relation::{self, Right, Sub, Sup};

#[cfg(feature = "math-script-scope")]
mod scope;

/// Only change the attachment of the leader's own groups. A plausible
/// alternative with a different digit is not evidence for this layout.
#[cfg(feature = "math-scope-rank")]
pub(super) fn prefer(ink: &Ink, list: &mut [MathCandidate]) {
    let Some(first) = list.first() else { return };
    let Some((edge, sign)) = scope::attachment(ink, first) else {
        return;
    };
    let mut groups = first.symbols.iter().collect::<Vec<_>>();
    groups[1..=sign].rotate_right(1);
    let links = [(0, 1, edge), (1, 2, Right), (0, 3, Right), (3, 4, Right)];
    let Some(index) = list.iter().take(5).position(|candidate| {
        candidate.unassigned.is_empty()
            && candidate.symbols.len() == groups.len()
            && candidate
                .symbols
                .iter()
                .zip(&groups)
                .all(|(a, b)| a.label == b.label && a.ink == b.ink)
            && candidate.relations.len() == links.len()
            && links.iter().all(|&(parent, child, relation)| {
                candidate
                    .relations
                    .iter()
                    .any(|e| (e.parent, e.child, e.relation) == (parent, child, relation))
            })
    }) else {
        return;
    };
    // These scores describe rank slots, not calibrated probabilities.
    // Keep the relative order of every other reading.
    for i in (1..=index).rev() {
        let (left, right) = list.split_at_mut(i);
        std::mem::swap(&mut left[i - 1].score, &mut right[0].score);
        list.swap(i - 1, i);
    }
}

fn attachment(ink: &Ink, c: &MathCandidate) -> Option<(Relation, bool)> {
    let [base, one, two, three, four] = c.symbols.as_slice() else {
        return None;
    };
    if !c.unassigned.is_empty()
        || c.score <= 0.
        || c.relations.len() != 4
        || !matches!(base.label.as_bytes(), [b] if b.is_ascii_alphanumeric())
        || !(1..=2).contains(&base.ink.len())
        || ink.strokes.len() != base.ink.len() + 5
    {
        return None;
    }
    let late = four.label == "-";
    let (minus, digit, plus, last) = if late {
        (four, one, two, three)
    } else {
        (one, two, three, four)
    };
    let edge = |a, b, r| {
        c.relations
            .iter()
            .any(|e| e.parent == a && e.child == b && e.relation == r)
    };
    // Restrict repairs to a digit misattached to the sign, or a trailing
    // sign with the entire continuation attached to the script digit.
    let eligible = if late {
        edge(0, 4, Right)
            && (edge(0, 1, Sup) || edge(0, 1, Sub))
            && edge(1, 2, Right)
            && edge(2, 3, Right)
    } else {
        edge(0, 1, Right) && edge(1, 2, Sub) && edge(1, 3, Right) && edge(3, 4, Right)
    };
    if !eligible
        || minus.label != "-"
        || plus.label != "+"
        || ![digit, last]
            .iter()
            .all(|s| matches!(s.label.as_bytes(), [b'0'..=b'9']))
    {
        return None;
    }
    let ([s], [d], [p, q], [z]) = (
        minus.ink.as_slice(),
        digit.ink.as_slice(),
        plus.ink.as_slice(),
        last.ink.as_slice(),
    ) else {
        return None;
    };
    let mut used = [false; 7];
    let mut whole = |r: &crate::InkRange| {
        let path = ink.strokes.get(r.stroke as usize)?;
        if r.start != 0
            || r.end < 2
            || r.end as usize != path.points.len()
            || std::mem::replace(&mut used[r.stroke as usize], true)
        {
            return None;
        }
        Node::new(path).ok()
    };
    let mut a = whole(&base.ink[0])?;
    if let Some(second) = base.ink.get(1) {
        let other = whole(second)?;
        if a.gap(other) > 0. || a.top > other.bottom || other.top > a.bottom {
            return None;
        }
        a.top = a.top.min(other.top);
        a.bottom = a.bottom.max(other.bottom);
        a.right = a.right.max(other.right);
    }
    let (bar, b, left, right, tail) = (whole(s)?, whole(d)?, whole(p)?, whole(q)?, whole(z)?);
    let (across, down) = if left.flat() {
        (left, right)
    } else {
        (right, left)
    };
    let h = tail.h();
    if h <= 0.
        || !across.flat()
        || !bar.flat()
        || !(0.45 * h..=1.1 * h).contains(&across.w())
        || !(0.45 * h..=1.1 * h).contains(&down.h())
        || down.w() > 0.25 * down.h()
        || (across.x() - down.x()).abs() > 0.2 * across.w()
        || (across.y() - down.y()).abs() > 0.2 * down.h()
        || (across.y() - tail.y()).abs() > 0.2 * h
        || (a.top - tail.top).abs() > 0.35 * h
        || !(0.7 * h..=2.1 * h).contains(&a.h())
        || !(0.35 * h..=0.85 * h).contains(&b.h())
        || !(0.3 * b.h()..=1.5 * b.h()).contains(&bar.w())
        || (bar.y() - b.y()).abs() > 0.2 * b.h()
        || a.right >= bar.left
        || bar.right >= b.left
        || b.right >= across.left
        || across.right >= tail.left
        || a.gap(bar) > 1.5 * b.h()
        || bar.gap(b) > b.h()
        || b.gap(across) > 2. * h
        || across.gap(tail) > h
    {
        return None;
    }
    let relation = if bar.bottom < tail.top && (b.bottom - tail.top).abs() <= 0.3 * h {
        Sup
    } else if bar.top > tail.bottom && (b.top - tail.bottom).abs() <= 0.3 * h {
        Sub
    } else {
        return None;
    };
    if late && !edge(0, 1, relation) {
        return None;
    }
    Some((relation, late))
}

pub(super) fn offer(ink: &Ink, list: &mut Vec<MathCandidate>) {
    if list.is_empty() || list.len() >= 16 {
        return;
    }
    let original = attachment(ink, &list[0]);
    let (relation, sign) = match original {
        Some((edge, late)) => (edge, if late { 4 } else { 1 }),
        #[cfg(feature = "math-script-scope")]
        None => match scope::attachment(ink, &list[0]) {
            Some(found) => found,
            None => return,
        },
        #[cfg(not(feature = "math-script-scope"))]
        None => return,
    };
    let mut extra = list[0].clone();
    extra.symbols[1..=sign].rotate_right(1);
    extra.relations = [
        (0, 1, relation),
        (1, 2, Right),
        (0, 3, Right),
        (3, 4, Right),
    ]
    .into_iter()
    .map(|(parent, child, relation)| MathRelation {
        parent,
        child,
        relation,
    })
    .collect();
    let slot = list.len().min(4);
    extra.score = list[slot - 1].score;
    #[cfg(not(feature = "math-return-seven"))]
    insert_unique(list, slot, extra);
    #[cfg(feature = "math-return-seven")]
    if insert_unique(list, slot, extra) && original.is_some() && slot == 4 && list.len() < 16 {
        offer_seven(ink, list);
    }
}

#[cfg(feature = "math-return-seven")]
fn offer_seven(ink: &Ink, list: &mut Vec<MathCandidate>) {
    // The attachment check already verified the full operand stroke.
    // A late sign was moved to index one before we look up its operand.
    let script = &list[4];
    let digit = &script.symbols[2];
    if digit.label != "1" || !super::seven::script_shape(ink, digit.ink[0].stroke as usize) {
        return;
    }
    let Some(seven) = list
        .iter()
        .filter(|c| c.unassigned.is_empty())
        .flat_map(|c| &c.symbols)
        .find(|s| s.label == "7" && s.ink == digit.ink && s.score > 0.)
    else {
        return;
    };
    let mut variant = script.clone();
    variant.symbols[2] = seven.clone();
    insert_unique(list, 4, variant);
}

fn insert_unique(list: &mut Vec<MathCandidate>, slot: usize, mut extra: MathCandidate) -> bool {
    let graph = crate::math_parse::candidate_graph(&extra);
    let (Ok(latex), Ok(mathml)) = (graph.canonical_latex(), graph.mathml()) else {
        return false;
    };
    if list.iter().any(|c| c.latex == latex) {
        return false;
    }
    extra.latex = latex;
    extra.mathml = mathml;
    list.insert(slot, extra);
    true
}

#[cfg(test)]
mod tests {
    #[test]
    #[cfg(feature = "math-scope-rank")]
    fn rank_only_an_existing_signed_return_and_preserve_scores() {
        let (ink, first) = sample();
        let mut list = vec![first.clone()];
        offer(&ink, &mut list);
        list[1].score = 0.4;
        let before = list.clone();
        prefer(&ink, &mut list);
        assert_eq!(list[0].latex, "v ^ { - 1 } + 3");
        assert_eq!(list[1].latex, first.latex);
        assert_eq!([list[0].score, list[1].score], [0.7, 0.4]);
        for case in 0..5 {
            let mut list = before.clone();
            let mut ink = ink.clone();
            match case {
                0 => list[1].symbols[2].label = "7".into(),
                1 => list[1].symbols[2].ink[0].stroke = 0,
                2 => list[1].relations[2].parent = 2,
                3 => ink.strokes[5].points[0].y = 12.,
                _ => list[1].relations[0].relation = Sub,
            }
            let original = list.clone();
            prefer(&ink, &mut list);
            assert_eq!(list, original);
        }
    }

    use super::*;
    use crate::{math::MathSymbol, InkRange, Point, Stroke};

    fn sample() -> (Ink, MathCandidate) {
        let line = |x, y, u, v| Stroke {
            points: vec![Point::new(x, y), Point::new(u, v)],
        };
        let ink = Ink {
            strokes: vec![
                line(0., 0., 10., 20.),
                line(30., -11., 32., 1.),
                line(42., 10., 58., 10.),
                line(50., 2., 50., 18.),
                line(65., 0., 70., 20.),
                line(15., -5., 25., -5.),
            ],
        };
        let symbol = |label: &str, ids: &[u32]| MathSymbol {
            label: label.into(),
            ink: ids
                .iter()
                .map(|&stroke| InkRange {
                    stroke,
                    start: 0,
                    end: 2,
                })
                .collect(),
            alternatives: vec![],
            score: 0.8,
        };
        let first = MathCandidate {
            symbols: vec![
                symbol("v", &[0]),
                symbol("1", &[1]),
                symbol("+", &[2, 3]),
                symbol("3", &[4]),
                symbol("-", &[5]),
            ],
            relations: [(0, 1, Sup), (1, 2, Right), (2, 3, Right), (0, 4, Right)]
                .into_iter()
                .map(|(parent, child, relation)| MathRelation {
                    parent,
                    child,
                    relation,
                })
                .collect(),
            unassigned: vec![],
            score: 0.7,
            latex: "v ^ { 1 + 3 } -".into(),
            mathml: String::new(),
        };
        (ink, first)
    }

    #[test]
    #[cfg(feature = "math-return-seven")]
    fn return_seven_requires_both_geometry_and_a_matching_whole_stroke() {
        let (mut ink, mut first) = sample();
        ink.strokes[1].points = vec![
            Point::new(30., -11.),
            Point::new(38., -11.),
            Point::new(33., 1.),
        ];
        first.symbols[1].ink[0].end = 3;
        let mut donor = first.clone();
        donor.symbols[1].label = "7".into();
        donor.symbols[1].score = 0.1;
        donor.latex = "v ^ { 7 + 3 } -".into();
        let mut source = vec![first; 4];
        source.push(donor);
        for case in 0..6 {
            let mut list = source.clone();
            let mut ink = ink.clone();
            match case {
                1 => list[4].symbols[1].ink[0].start = 1,
                2 => list[4].symbols[1].label = "1".into(),
                3 => ink.strokes[1].points[0].y += 1.4,
                4 => list.resize(15, list[0].clone()),
                5 => list[4].latex = "v ^ { - 7 } + 3".into(),
                _ => {}
            }
            let original = list.clone();
            offer(&ink, &mut list);
            if case == 0 {
                let extra = list.remove(4);
                assert_eq!(extra.latex, "v ^ { - 7 } + 3");
                assert_eq!(extra.symbols[2], original[4].symbols[1]);
                assert!(extra.mathml.contains('7'));
                assert_eq!(extra.relations, list[4].relations);
            }
            assert_eq!(list.remove(4).latex, "v ^ { - 1 } + 3");
            assert_eq!(list, original);
        }
    }

    #[test]
    #[cfg(feature = "math-script-scope")]
    fn scope_recovers_multistroke_scripts_without_relabelling() {
        for (dy, expected) in [(0., "v ^ { - 7 } + 3"), (30., "v _ { - 7 } + 3")] {
            let (mut ink, mut first) = sample();
            ink.strokes.push(Stroke {
                points: vec![Point::new(28., -6.), Point::new(34., -6.)],
            });
            first.symbols[1].label = "7".into();
            first.symbols[1].ink.push(InkRange {
                stroke: 6,
                start: 0,
                end: 2,
            });
            for i in [1, 5, 6] {
                for p in &mut ink.strokes[i].points {
                    p.y += dy;
                }
            }
            first.symbols[2..].rotate_right(1);
            first.relations[0].relation = Right;
            first.relations[3].parent = 3;
            first.latex = "v 7 - + 3".into();
            let mut list = vec![first.clone()];
            offer(&ink, &mut list);
            assert_eq!(list.len(), 2);
            assert_eq!(list[0], first);
            assert_eq!(list[1].latex, expected);
            assert_eq!(list[1].symbols[2], first.symbols[1]);
            assert_eq!(list[1].symbols[1], first.symbols[2]);
            offer(&ink, &mut list);
            assert_eq!(list.len(), 2);
        }
    }

    #[test]
    #[cfg(feature = "math-script-scope")]
    fn scope_rejects_detached_marks_partial_ranges_and_false_baselines() {
        for case in 0..6 {
            let (mut ink, mut first) = sample();
            first.symbols[1..].rotate_right(1);
            first.relations[0].relation = Right;
            first.relations[3].parent = 3;
            first.latex = "v - 1 + 3".into();
            match case {
                0 => first.symbols[2].ink[0].start = 1,
                1 => first.symbols[2].ink[0].stroke = 5,
                2 => ink.strokes[5].points[0].x = 10.,
                3 => ink.strokes[4].points[0].y = -15.,
                4 => first.relations[0].relation = inkcommons_math::Relation::Above,
                _ => {
                    ink.strokes.push(Stroke {
                        points: vec![Point::new(29., -20.), Point::new(33., -20.)],
                    });
                    first.symbols[2].ink.push(InkRange {
                        stroke: 6,
                        start: 0,
                        end: 2,
                    });
                }
            }
            let mut list = vec![first.clone()];
            offer(&ink, &mut list);
            assert_eq!(list, [first]);
        }
    }

    #[test]
    fn late_sign_keeps_its_stroke_and_the_continuation_returns_to_base() {
        let (ink, first) = sample();
        let mut list = vec![first.clone()];
        offer(&ink, &mut list);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0], first);
        assert_eq!(list[1].latex, "v ^ { - 1 } + 3");
        assert_eq!(list[1].symbols[1].ink[0].stroke, 5);
        assert_eq!(list[1].relations[2].parent, 0);
        offer(&ink, &mut list);
        assert_eq!(list.len(), 2);
        let mut full = vec![first.clone(); 16];
        offer(&ink, &mut full);
        assert_eq!(full, vec![first; 16]);
    }

    #[test]
    fn abstain_on_contact_bad_ownership_or_a_plus_in_the_script() {
        for case in 0..5 {
            let (mut ink, mut first) = sample();
            match case {
                0 => ink.strokes[5].points[0].x = 10.,
                1 => first.symbols[4].ink[0].stroke = 1,
                2 => first.symbols[0].ink[0].end = 1,
                3 => first.relations[0].relation = Sub,
                _ => {
                    for p in ink.strokes[2..5].iter_mut().flat_map(|s| &mut s.points) {
                        p.y -= 15.;
                    }
                }
            }
            let mut list = vec![first.clone()];
            offer(&ink, &mut list);
            assert_eq!(list, [first]);
        }
    }
}
