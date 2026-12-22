//! Single retry for a final horizontal stroke left as a dangling minus.
use super::{Bounds, Geometry, MathCandidate, Relation};

pub(super) fn detect(boxes: &[Bounds], first: &MathCandidate) -> Option<Geometry> {
    let last = boxes.len() - 1;
    let bar = first
        .symbols
        .iter()
        .position(|s| s.label == "-" && s.ink.len() == 1 && s.ink[0].stroke as usize == last)?;
    if !first.unassigned.is_empty()
        || first.relations.iter().any(|e| e.parent as usize == bar)
        || !first
            .relations
            .iter()
            .any(|e| e.child as usize == bar && e.relation == Relation::Right)
    {
        return None;
    }
    partition(boxes)
}

fn partition(boxes: &[Bounds]) -> Option<Geometry> {
    let (&(l, t, r, b), body) = boxes.split_last()?;
    let width = r - l;
    if width <= 0. || b - t > 0.15 * width {
        return None;
    }
    let mut sides = Vec::new();
    let mut tallest = 0_f32;
    for &(x, y, u, v) in body {
        if u < l || x > r {
            sides.push(0);
            continue;
        }
        let centre = (x + u) * 0.5;
        if !(l..=r).contains(&centre) || x < l - 0.15 * width || u > r + 0.15 * width {
            return None;
        }
        tallest = tallest.max(v - y);
        sides.push(if v < t {
            1
        } else if y > b {
            2
        } else {
            return None;
        });
    }
    let cut = sides.iter().position(|&s| s == 2)?;
    if tallest <= 0. || width < 1.5 * tallest || !sides[..cut].contains(&1) {
        return None;
    }
    let last = body.len();
    let mut order: Vec<_> = (0..=last).collect();
    order[cut..].rotate_right(1);
    sides.push(0);
    Some(Geometry {
        order,
        bar: Some(last),
        sides,
    })
}

// A layout retry must explain exactly the same glyphs with the same ink.
pub(super) fn same_symbols(a: &MathCandidate, b: &MathCandidate) -> bool {
    a.symbols.len() == b.symbols.len()
        && a.symbols.iter().all(|s| {
            b.symbols
                .iter()
                .any(|t| t.label == s.label && t.ink == s.ink)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_move_a_flat_separator_with_two_clear_rows() {
        let mut b = [
            (-20., 0., -10., 10.),
            (0., 0., 9., 10.),
            (1., 20., 11., 30.),
            (36., 10., 46., 20.),
            (0., 14., 30., 15.),
        ];
        let g = partition(&b).unwrap();
        assert_eq!(g.order, [0, 1, 4, 2, 3]);
        assert_eq!(g.sides, [0, 1, 2, 0, 0]);
        for bad in [
            (0., 1., 30., 2.),
            (0., 14., 30., 22.),
            (0., 40., 30., 41.),
            (0., 14., 5., 15.),
            (2., 14., 40., 15.),
        ] {
            b[4] = bad;
            assert!(partition(&b).is_none());
        }
    }
}
