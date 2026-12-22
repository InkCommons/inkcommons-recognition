//! One optional second reading for an unusually wide product with limits.
//! Only the temporary classifier input changes. Stroke indices stay identical.
use super::Node;
use crate::{math::MathRecognition, Ink};
use inkcommons_math::Relation;

fn geometry(nodes: &[Node], at: usize) -> Option<(f64, f64)> {
    let triple = &nodes[at..at + 3];
    let cap = triple
        .iter()
        .position(|s| s.w() > 0. && s.h() < 0.15 * s.w() && s.length < 1.4 * s.w())?;
    let bar = triple[cap];
    let a = triple[(cap + 1) % 3];
    let b = triple[(cap + 2) % 3];
    let bottom = a.bottom.max(b.bottom);
    let h = bottom - bar.y();
    let w = bar.w();
    if h <= 0.
        || !(0.8..=1.8).contains(&(w / h))
        || (a.x() - b.x()).abs() < 0.25 * w
        || (a.bottom - b.bottom).abs() > 0.2 * h
    {
        return None;
    }
    for leg in [a, b] {
        if leg.h() < 0.65 * h
            || leg.w() > 0.22 * h
            || leg.length > 1.3 * h
            || (leg.top - bar.y()).abs() > 0.22 * h
            || leg.left < bar.left
            || leg.right > bar.right
        {
            return None;
        }
    }
    let (mut upper, mut lower, mut right) = (false, false, false);
    for (i, s) in nodes.iter().enumerate() {
        if (at..at + 3).contains(&i) {
            continue;
        }
        let centered = (s.x() - bar.x()).abs() <= 0.6 * w;
        if s.bottom < bar.top {
            upper |= centered && bar.top - s.bottom < h;
        } else if s.top > bottom {
            lower |= centered && s.top - bottom < h;
        } else if s.left > bar.right {
            right |= s.left - bar.right < h && s.y() >= bar.top && s.y() <= bottom;
        } else if s.right >= bar.left {
            return None;
        }
    }
    (upper && lower && right).then_some((bar.x(), 0.6 * h / w))
}

fn normalize(ink: &Ink) -> Option<(usize, Ink)> {
    if !(6..=32).contains(&ink.strokes.len()) {
        return None;
    }
    let nodes = ink
        .strokes
        .iter()
        .map(Node::new)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let mut found = (0..=nodes.len() - 3).filter_map(|at| geometry(&nodes, at).map(|g| (at, g)));
    let (at, (center, scale)) = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let mut copy = ink.clone();
    for stroke in &mut copy.strokes[at..at + 3] {
        for p in &mut stroke.points {
            p.x = (center + (f64::from(p.x) - center) * scale) as f32;
        }
    }
    Some((at, copy))
}

pub(super) fn extend(
    ink: &Ink,
    n: usize,
    out: &mut MathRecognition,
    read: impl FnOnce(&Ink) -> Option<MathRecognition>,
) {
    let limit = n.min(16);
    if out.candidates.is_empty() || out.candidates.len() >= limit || out.partial {
        return;
    }
    let Some((at, copy)) = normalize(ink) else {
        return;
    };
    let Some(second) = read(&copy) else {
        return;
    };
    if second.partial || second.vocabulary != out.vocabulary || second.validate_for(ink).is_err() {
        return;
    }
    for mut c in second.candidates {
        if !c.unassigned.is_empty() || out.candidates.iter().any(|a| a.latex == c.latex) {
            continue;
        }
        let matches = c.symbols.iter().enumerate().any(|(i, s)| {
            s.label == r"\prod"
                && s.ink.len() == 3
                && (at..at + 3).all(|j| {
                    s.ink.iter().any(|r| {
                        r.stroke as usize == j
                            && r.start == 0
                            && r.end as usize == ink.strokes[j].points.len()
                    })
                })
                && [Relation::Above, Relation::Below, Relation::Right]
                    .iter()
                    .all(|rel| {
                        c.relations
                            .iter()
                            .any(|r| r.parent as usize == i && r.relation == *rel)
                    })
        });
        if matches {
            if let Some(last) = out.candidates.last() {
                c.score = c.score.min(last.score);
            }
            out.candidates.push(c);
            if out.candidates.len() == limit {
                break;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Point, Stroke};
    fn segment(x: f32, y: f32, u: f32, v: f32) -> Stroke {
        Stroke {
            points: [(x, y), (u, v)]
                .map(|(x, y)| Point {
                    x,
                    y,
                    t: None,
                    pressure: None,
                })
                .to_vec(),
        }
    }
    fn sample() -> Ink {
        Ink {
            strokes: vec![
                segment(0., 0., 12., 0.),
                segment(2., 1., 2., 10.),
                segment(10., 1., 10., 10.),
                segment(5., -3., 6., -2.),
                segment(1., 12., 4., 14.),
                segment(15., 3., 15., 7.),
            ],
        }
    }
    #[test]
    fn only_a_copy_of_the_operator_changes() {
        for shift in 0..3 {
            let mut ink = sample();
            ink.strokes[..3].rotate_left(shift);
            let before = ink.clone();
            let (at, alt) = normalize(&ink).unwrap();
            assert_eq!(at, 0);
            assert_eq!(ink, before);
            assert_eq!(ink.strokes[3..], alt.strokes[3..]);
            let bar = &alt.strokes[(3 - shift) % 3];
            assert_eq!(bar.points[1].x - bar.points[0].x, 6.);
            assert_eq!(bar.points[0].y, 0.);
        }
    }
    #[test]
    fn reject_missing_limits_crossing_stems_and_unrelated_ink() {
        for i in 0..6 {
            let mut ink = sample();
            ink.strokes[i] = segment(20., 40., 21., 41.);
            assert!(normalize(&ink).is_none());
        }
        let mut ink = sample();
        ink.strokes[1] = segment(1., 1., 9., 10.);
        assert!(normalize(&ink).is_none());
        let mut ink = sample();
        ink.strokes.push(segment(1., 3., 8., 3.));
        assert!(normalize(&ink).is_none());
    }
}
