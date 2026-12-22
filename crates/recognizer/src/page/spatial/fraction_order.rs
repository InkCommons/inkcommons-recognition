//! A single speculative permutation inside an isolated two-row block.
//! No global sort, no point edits and no label substitutions.
use super::{Bounds, Geometry};
use crate::Point;

fn diagonal(points: &[Point], b: Bounds, rising_x: bool) -> bool {
    let (Some(a), Some(z)) = (points.first(), points.last()) else {
        return false;
    };
    let (w, h) = (b.2 - b.0, b.3 - b.1);
    let dx = if rising_x { z.x - a.x } else { a.x - z.x };
    let len = points
        .windows(2)
        .map(|p| (p[1].x - p[0].x).hypot(p[1].y - p[0].y))
        .sum::<f32>();
    w.min(h) > 0.
        && w.min(h) >= 0.5 * w.max(h)
        && dx >= 0.9 * w
        && z.y - a.y >= 0.9 * h
        && len <= 1.08 * w.hypot(h)
}

fn aligned(a: Bounds, b: Bounds) -> bool {
    a.2.min(b.2) - a.0.max(b.0) >= 0.75 * (a.2 - a.0).max(b.2 - b.0)
        && a.3.min(b.3) - a.1.max(b.1) >= 0.75 * (a.3 - a.1).max(b.3 - b.1)
}

// Require one wide, flat separator. All strokes in its span must belong
// unambiguously to one side. Preserve contiguous outside ink and reject
// interleaved rows, delayed dots between groups and competing rules.
pub(super) fn plan<'a>(boxes: &[Bounds], path: impl Fn(usize) -> &'a [Point]) -> Option<Geometry> {
    let bars = boxes
        .iter()
        .enumerate()
        .filter(|(_, b)| b.2 > b.0 && b.3 - b.1 <= 0.15 * (b.2 - b.0));
    let (bar, &(l, t, r, b)) = bars.max_by(|(_, a), (_, b)| (a.2 - a.0).total_cmp(&(b.2 - b.0)))?;
    let width = r - l;
    let mut sides = vec![0; boxes.len()];
    let mut rows = [Vec::new(), Vec::new()];
    let mut changes = 0;
    let mut previous = 0;
    let mut tallest = 0_f32;
    for (i, &(x, y, u, v)) in boxes.iter().enumerate() {
        if i == bar {
            continue;
        }
        if u - x >= 0.75 * width && v - y <= 0.15 * (u - x) {
            return None;
        }
        if u < l || x > r {
            continue;
        }
        if x < l || u > r {
            return None;
        }
        let side = if v < t {
            1
        } else if y > b {
            2
        } else {
            return None;
        };
        if previous != 0 && previous != side {
            changes += 1;
        }
        previous = side;
        sides[i] = side;
        rows[side as usize - 1].push(i);
        tallest = tallest.max(v - y);
    }
    if changes != 1 || tallest <= 0. || width < 1.5 * tallest {
        return None;
    }
    let first = sides.iter().position(|&s| s != 0)?;
    let last = sides.iter().rposition(|&s| s != 0)?;
    if (first..=last).any(|i| i != bar && sides[i] == 0)
        || (bar != boxes.len() - 1
            && !(first < bar && bar < last && sides[bar - 1] != sides[bar + 1]))
    {
        return None;
    }
    let mut swapped = false;
    for row in &mut rows {
        for j in 1..row.len() {
            let (a, d) = (row[j - 1], row[j]);
            if aligned(boxes[a], boxes[d])
                && diagonal(path(a), boxes[a], false)
                && diagonal(path(d), boxes[d], true)
            {
                if swapped {
                    return None;
                }
                row.swap(j - 1, j);
                swapped = true;
            }
        }
    }
    if sides[first] != 2 && !swapped {
        return None;
    }
    let mut order: Vec<_> = (0..first).collect();
    order.extend(&rows[0]);
    order.push(bar);
    order.extend(&rows[1]);
    order.extend((last + 1..boxes.len()).filter(|&i| i != bar));
    Some(Geometry {
        bar: Some(bar),
        order,
        sides,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    const TOP: Bounds = (3., 1., 15., 11.);
    const BASE: Bounds = (8., 21., 18., 31.);
    const BAR: Bounds = (0., 16., 28., 16.);
    #[test]
    fn lower_row_first_preserves_outside_columns() {
        let left = (-20., 2., -5., 30.);
        let right = (34., 6., 48., 20.);
        let g = plan(&[left, BASE, BAR, TOP, right], |_| &[]).unwrap();
        assert_eq!(g.bar, Some(2));
        assert_eq!(g.order, [0, 3, 2, 1, 4]);
        assert_eq!(g.sides, [0, 2, 0, 1, 0]);
        assert_eq!(
            plan(&[BASE, TOP, right, BAR], |_| &[]).unwrap().order,
            [1, 3, 0, 2]
        );
    }
    #[test]
    fn reject_ambiguous_or_already_ordered_ink() {
        for case in [
            vec![TOP, BAR, BASE],
            vec![TOP, BASE, BAR],
            vec![BASE, BAR, TOP, BAR],
            vec![BASE, BAR, BASE],
            vec![BASE, BAR, TOP, BASE],
            vec![BASE, BAR, (1., 2., 14., 18.)],
            vec![BASE, (1., 16., 4., 16.), TOP],
            vec![BASE, (1., 16., 28., 22.), TOP],
            vec![BASE, (38., 1., 40., 1.), BAR, TOP],
        ] {
            assert!(plan(&case, |_| &[]).is_none());
        }
    }
    #[test]
    fn require_diagonals_through_the_same_center() {
        static D: [Point; 2] = [pt(15., 1.), pt(3., 11.)];
        static A: [Point; 2] = [pt(3., 1.), pt(15., 11.)];
        const fn pt(x: f32, y: f32) -> Point {
            Point {
                x,
                y,
                t: None,
                pressure: None,
            }
        }
        let b = [TOP, TOP, BAR, BASE];
        let g = plan(&b, |i| if i == 0 { &D } else { &A }).unwrap();
        assert_eq!(g.order, [1, 0, 2, 3]);
        assert!(plan(&b, |i| if i == 0 { &A } else { &D }).is_none());
        assert!(plan(&b, |_| &D).is_none());
        assert!(plan(&[TOP, (14., 1., 26., 11.), BAR, BASE], |i| if i == 0 {
            &D
        } else {
            &A
        })
        .is_none());
    }
}
