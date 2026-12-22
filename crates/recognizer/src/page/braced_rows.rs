//! Narrow page proposal for two equations after a single tall left brace.
//! The brace remains unresolved. No relation between the two lines is inferred.
use super::{Graph, Node, PageLayout};
use crate::{Ink, Stroke};

fn brace(stroke: &Stroke, b: Node) -> bool {
    if b.h() <= 0. || !(0.06..=0.28).contains(&(b.w() / b.h())) || stroke.points.len() < 7 {
        return false;
    }
    let normalize =
        |p: &crate::Point| ((p.x as f64 - b.left) / b.w(), (p.y as f64 - b.top) / b.h());
    let (a, t) = normalize(&stroke.points[0]);
    let (z, u) = normalize(stroke.points.last().unwrap());
    if a.min(z) < 0.68 || (t - u).abs() < 0.85 {
        return false;
    }
    // Require two inset shoulders around the left-facing central cusp.
    let mut bands = [false; 3];
    for p in &stroke.points {
        let (x, y) = normalize(p);
        if (0.43..=0.57).contains(&y) && x <= 0.1 {
            bands[1] = true;
        }
        if (0.22..=0.78).contains(&x) {
            if (0.08..0.43).contains(&y) {
                bands[0] = true;
            }
            if (0.57..=0.92).contains(&y) {
                bands[2] = true;
            }
        }
        if !(0.4..=0.6).contains(&y) && x < 0.18 {
            return false;
        }
    }
    bands.into_iter().all(|v| v)
}

fn equation(nodes: &[Node], row: &[u32], b: Node) -> bool {
    if !(4..=30).contains(&row.len()) {
        return false;
    }
    let mut members: Vec<_> = row.iter().map(|&i| nodes[i as usize]).collect();
    members.sort_by(|a, b| a.left.total_cmp(&b.left));
    let mut right = b.right;
    for m in &members {
        if m.left - right > 0.42 * b.h() || m.w() > 0.45 * b.h() || m.h() > 0.45 * b.h() {
            return false;
        }
        right = right.max(m.right);
    }
    let bar = |n: Node| n.flat() && (0.045 * b.h()..=0.35 * b.h()).contains(&n.w());
    // An equals sign needs comparable parallel bars and ink on both sides.
    for (i, &a) in members.iter().enumerate().filter(|(_, n)| bar(**n)) {
        for &c in members[i + 1..].iter().filter(|n| bar(**n)) {
            let w = a.w().max(c.w());
            if a.w().min(c.w()) >= 0.68 * w
                && (a.x() - c.x()).abs() <= 0.18 * w
                && (0.12 * w..=0.8 * w).contains(&(a.y() - c.y()).abs())
                && members
                    .iter()
                    .any(|m| m.right < a.left.min(c.left) && m.h() > 0.06 * b.h())
                && members
                    .iter()
                    .any(|m| m.left > a.right.max(c.right) && m.h() > 0.06 * b.h())
            {
                return true;
            }
        }
    }
    false
}

pub(super) fn detect(ink: &Ink, graph: &Graph) -> Option<PageLayout> {
    // The graph may truncate neighbour lists. The node table still contains
    // every stroke, and this bounded scan does not use any neighbours.
    let nodes = &graph.nodes;
    if !(9..=61).contains(&nodes.len()) {
        return None;
    }
    let (index, &b) = nodes
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.left.total_cmp(&b.left))?;
    if !brace(&ink.strokes[index], b) {
        return None;
    }
    let mut spans = Vec::with_capacity(nodes.len() - 1);
    for (i, &n) in nodes.iter().enumerate() {
        if i == index {
            continue;
        }
        if n.left <= b.right
            || n.top < b.top - 0.05 * b.h()
            || n.bottom > b.bottom + 0.18 * b.h()
            || n.length == 0.
        {
            return None;
        }
        spans.push((n.top, n.bottom));
    }
    // Descenders may pass the cusp. Split only in actual whitespace
    // near the cusp, accounting for the full extent of every stroke.
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut bottom = spans[0].1;
    let mut widest = 0.06 * b.h();
    let mut split = None;
    for &(top, end) in &spans[1..] {
        let mid = (bottom + top) * 0.5;
        if top - bottom > widest && (mid - b.y()).abs() <= 0.18 * b.h() {
            widest = top - bottom;
            split = Some(mid);
        }
        bottom = bottom.max(end);
    }
    let split = split?;
    let mut rows = [Vec::new(), Vec::new()];
    for (i, n) in nodes.iter().enumerate() {
        if i != index {
            rows[usize::from(n.top > split)].push(i as u32);
        }
    }
    rows.iter()
        .all(|r| equation(nodes, r, b))
        .then(|| PageLayout {
            math: rows.into(),
            unresolved: vec![index as u32],
            overflow: graph.overflow,
            ..PageLayout::default()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Point, Stroke};

    fn sample() -> Ink {
        let path = |p: &[(f32, f32)]| Stroke {
            points: p.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        };
        let mut strokes = vec![path(&[
            (10., 0.),
            (5., 10.),
            (5., 40.),
            (0., 50.),
            (5., 60.),
            (5., 90.),
            (10., 100.),
        ])];
        for y in [10., 65.] {
            strokes.extend([
                path(&[(23., y), (30., y + 23.)]),
                path(&[(31., y), (22., y + 23.)]),
                path(&[(39., y + 9.), (53., y + 9.)]),
                path(&[(39., y + 14.), (53., y + 14.)]),
                path(&[(65., y), (65., y + 23.)]),
            ]);
        }
        Ink { strokes }
    }

    fn run(ink: &Ink) -> Option<PageLayout> {
        detect(ink, &Graph::new(ink).unwrap())
    }

    #[test]
    fn preserves_ordinals_in_both_orders() {
        let mut ink = sample();
        for offset in [1, 0] {
            let page = run(&ink).unwrap();
            assert_eq!(
                page.math,
                [
                    (offset..offset + 5).collect::<Vec<_>>(),
                    (offset + 5..offset + 10).collect()
                ]
            );
            assert_eq!(page.unresolved, [if offset == 1 { 0 } else { 10 }]);
            ink.strokes.rotate_left(1);
        }
    }

    #[test]
    fn allows_descenders_when_there_is_still_a_gap() {
        let mut ink = sample();
        ink.strokes[1].points[1].y = 53.;
        ink.strokes[6].points[1].y = 108.;
        assert_eq!(run(&ink).unwrap().math[1], [6, 7, 8, 9, 10]);
        ink.strokes[1].points[1].y = 66.;
        assert!(run(&ink).is_none());
    }

    #[test]
    fn dense_rows_preserve_the_graph_warning_and_all_strokes() {
        let mut ink = sample();
        for x in 0..10 {
            let mut digit = ink.strokes[5].clone();
            for p in &mut digit.points {
                p.x += x as f32 + 1.;
            }
            ink.strokes.push(digit);
        }
        let page = super::super::analyze_page(&ink, Default::default()).unwrap();
        assert!(page.overflow);
        assert!(run(&ink).unwrap().overflow);
        assert_eq!(
            page.math,
            [(1..6).chain(11..21).collect::<Vec<_>>(), (6..11).collect()]
        );
        assert_eq!(page.unresolved, [0]);
    }

    #[test]
    fn rejects_split_relation_crossing_stroke_or_straight_separator() {
        for case in 0..4 {
            let mut ink = sample();
            match case {
                0 => ink.strokes[4].points[0].y += 12.,
                1 => ink.strokes[1].points[1].y = 60.,
                2 => ink.strokes[0].points.iter_mut().for_each(|p| p.x = 0.),
                _ => ink.strokes.push(Stroke { points: vec![] }),
            }
            assert!(run(&ink).is_none());
        }
    }
}
