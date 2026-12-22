//! A detached negative script can be missing from every ranked reading.
//! Only offer another attachment for a complete horizontal leader.
use super::{signed_power::chain, Node};
use crate::math::MathCandidate;
use crate::Ink;
use inkcommons_math::Relation;

fn attachment(ink: &Ink, c: &MathCandidate) -> Option<Relation> {
    let [base, sign, digit] = c.symbols.as_slice() else {
        return None;
    };
    if !chain(c, Relation::Right)
        || c.score <= 0.
        || !matches!(base.label.as_bytes(), [b] if b.is_ascii_alphanumeric())
        || sign.label != "-"
        || !matches!(digit.label.as_bytes(), [b'0'..=b'9'])
        || c.symbols.iter().any(|s| s.score < 0.5)
        || !(1..=2).contains(&base.ink.len())
        || ink.strokes.len() != base.ink.len() + 2
    {
        return None;
    }
    let ([s], [d]) = (sign.ink.as_slice(), digit.ink.as_slice()) else {
        return None;
    };
    let mut used = [false; 4];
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
    let bar = whole(s)?;
    let b = whole(d)?;
    let h = b.h();
    if h <= 0.
        || !(0.2 * a.h()..=0.9 * a.h()).contains(&h)
        || !bar.flat()
        || !(h / 3.0..=1.5 * h).contains(&bar.w())
        || (bar.y() - b.y()).abs() > 0.25 * h
        || a.right >= bar.left
        || bar.right >= b.left
        || a.gap(bar) > 1.5 * h
        || bar.gap(b) > h
    {
        return None;
    }
    // A raised digit can overlap the top slightly. Its sign must clear
    // the base. For a low script measure from the top to allow descenders.
    if bar.bottom < a.top && (a.top - h..=a.top + h / 5.).contains(&b.bottom) {
        Some(Relation::Sup)
    } else if bar.top > a.y() && (a.top + h..=a.bottom + h / 2.).contains(&b.top) {
        Some(Relation::Sub)
    } else {
        None
    }
}

pub(super) fn offer(ink: &Ink, weight: Option<f32>, list: &mut Vec<MathCandidate>) {
    if !weight.is_some_and(|w| w > 0.) || list.is_empty() || list.len() >= 16 {
        return;
    }
    let first = &list[0];
    let Some(edge) = attachment(ink, first) else {
        return;
    };
    if list.iter().any(|c| {
        chain(c, edge)
            && c.symbols.len() == 3
            && c.symbols
                .iter()
                .zip(&first.symbols)
                .all(|(a, b)| a.ink == b.ink)
    }) {
        return;
    }
    let mut extra = first.clone();
    for r in &mut extra.relations {
        if r.parent == 0 {
            r.relation = edge;
        }
    }
    let graph = crate::math_parse::candidate_graph(&extra);
    let (Ok(latex), Ok(mathml)) = (graph.canonical_latex(), graph.mathml()) else {
        return;
    };
    if list.iter().any(|c| c.latex == latex) {
        return;
    }
    extra.latex = latex;
    extra.mathml = mathml;
    // Keep every original reading and the first four positions. The
    // neighboring score only orders this uncalibrated alternative.
    let slot = 4.min(list.len());
    extra.score = list[slot - 1].score;
    list.insert(slot, extra);
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::math::{MathRelation, MathSymbol};
    use crate::{InkRange, Point, Stroke};

    pub(in crate::page) fn sample(axis: f32) -> (Ink, MathCandidate) {
        let line = |x, y, u, v| Stroke {
            points: vec![Point::new(x, y), Point::new(u, v)],
        };
        let ink = Ink {
            strokes: vec![
                line(0., 0., 14., 24.),
                line(14., 0., 0., 24.),
                line(34., axis - 7., 34., axis + 7.),
                line(19., axis, 29., axis),
            ],
        };
        let range = |stroke| InkRange {
            stroke,
            start: 0,
            end: 2,
        };
        let symbol = |label: &str, ink| MathSymbol {
            label: label.into(),
            ink,
            score: 0.9,
            alternatives: vec![],
        };
        let row = MathCandidate {
            score: 0.8,
            symbols: vec![
                symbol("x", vec![range(0), range(1)]),
                symbol("-", vec![range(3)]),
                symbol("1", vec![range(2)]),
            ],
            relations: (0..2)
                .map(|parent| MathRelation {
                    parent,
                    child: parent + 1,
                    relation: Relation::Right,
                })
                .collect(),
            latex: "x - 1".into(),
            mathml: String::new(),
            unassigned: vec![],
        };
        (ink, row)
    }

    #[test]
    fn offers_only_the_missing_attachment_even_with_a_late_sign() {
        for (axis, edge, expected) in [
            (-5., Relation::Sup, "x ^ { - 1 }"),
            (27., Relation::Sub, "x _ { - 1 }"),
        ] {
            let (ink, row) = sample(axis);
            let mut list = vec![row.clone()];
            offer(&ink, Some(0.25), &mut list);
            assert_eq!(list.len(), 2);
            assert_eq!(list[0], row);
            assert_eq!(list[1].symbols, row.symbols);
            assert!(chain(&list[1], edge));
            assert_eq!(list[1].latex, expected);
            assert!(list[1].mathml.contains(if edge == Relation::Sup {
                "msup"
            } else {
                "msub"
            }));
            offer(&ink, Some(0.25), &mut list);
            assert_eq!(list.len(), 2);
        }
    }

    #[test]
    fn rejects_rows_contact_microstrokes_and_misalignment() {
        let unchanged = |ink, row: MathCandidate| {
            let mut list = vec![row.clone()];
            offer(&ink, Some(0.25), &mut list);
            assert_eq!(list, [row]);
        };
        for axis in [0., 12., 16., -30., 50.] {
            let (ink, row) = sample(axis);
            unchanged(ink, row);
        }
        for (start, end, y) in [
            (14., 29., -5.),
            (19., 34., -5.),
            (19., 19.2, -5.),
            (19., 29., 0.),
            (19., 29., -10.),
        ] {
            let (mut ink, row) = sample(-5.);
            ink.strokes[3].points = vec![Point::new(start, y), Point::new(end, y)];
            unchanged(ink, row);
        }
        let (mut ink, row) = sample(28.);
        ink.strokes[3].points.iter_mut().for_each(|p| p.y = 12.);
        unchanged(ink, row);
    }

    #[test]
    fn refuses_full_or_incomplete_readings() {
        let (ink, row) = sample(-5.);
        let mut list = vec![row.clone(); 16];
        offer(&ink, Some(0.25), &mut list);
        assert_eq!(list, vec![row.clone(); 16]);
        for field in 0..4 {
            let mut c = row.clone();
            match field {
                0 => c.symbols[1].ink[0].end = 1,
                1 => c.symbols[1].score = 0.1,
                2 => c.symbols[0].ink[0].stroke = 1,
                _ => c.unassigned.push(c.symbols[0].ink[0]),
            }
            let mut list = vec![c.clone()];
            offer(&ink, Some(0.25), &mut list);
            assert_eq!(list, [c]);
        }
    }

    #[test]
    fn keeps_an_unranked_pool_intact_and_inserts_after_four() {
        let (ink, row) = sample(-5.);
        for weight in [None, Some(0.), Some(-0.2)] {
            let mut list = vec![row.clone()];
            offer(&ink, weight, &mut list);
            assert_eq!(list.as_slice(), std::slice::from_ref(&row));
        }
        let mut list = vec![row; 6];
        for (i, c) in list.iter_mut().enumerate() {
            c.score -= i as f64 * 0.1;
        }
        let original = list.clone();
        offer(&ink, Some(0.25), &mut list);
        let added = list.remove(4);
        assert!(chain(&added, Relation::Sup));
        assert_eq!(added.score, original[3].score);
        assert_eq!(list, original);
    }
}
