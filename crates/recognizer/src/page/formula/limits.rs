//! Recover a lower limit written between an operator and the rest of
//! its formula. Only use the initial ownership map for evidence.
use super::{Graph, Node, Unit};
use std::collections::BTreeMap;

type Groups = BTreeMap<usize, Vec<u32>>;

pub(super) fn recover(
    g: &Graph,
    units: &[Unit],
    unit_of: &[Option<usize>],
    grows: &[bool],
    groups: &mut Groups,
) {
    let mut owners = vec![None; g.nodes.len()];
    for (&id, strokes) in groups.iter() {
        for &s in strokes {
            owners[s as usize] = Some(id);
        }
    }
    // Never reuse a recovered stroke in a nested window.
    let mut resume = 0;
    for (i, &id) in owners.iter().enumerate() {
        let (Some(id), Some(u)) = (id, unit_of[i]) else {
            continue;
        };
        let op = units[u];
        if i < resume || !grows[id] || !op.op || op.seed || op.word || !groups.contains_key(&id) {
            continue;
        }
        let tail = &owners[i + 1..];
        let nodes = &g.nodes[i + 1..];
        let available = |k: usize| unit_of[i + 1 + k].is_some_and(|u| !units[u].word);
        // The dot of a cursive function can itself be detached.
        if let Some(len) = arrow_limit(g.nodes[i], nodes) {
            if tail[len] == Some(id)
                && tail[..len].iter().all(|r| r.is_none() || *r == Some(id))
                && (0..len).all(available)
            {
                resume = i + 1 + len;
                let row = groups.get_mut(&id).expect("existing operator row");
                for (k, owner) in tail[..len].iter().enumerate() {
                    if owner.is_none() {
                        row.push((i + 1 + k) as u32);
                    }
                }
            }
        }
        // A sum or product may have extra pen strokes or an upper
        // limit before the lower row. Require the entire other region
        // to occupy this single gap, with the original row on both sides.
        let skip = tail.iter().take(4).take_while(|&&r| r == Some(id)).count();
        let Some(&Some(other)) = tail.get(skip) else {
            continue;
        };
        if skip == 4 || other == id || !grows[other] {
            continue;
        }
        let count = tail[skip..]
            .iter()
            .take(7)
            .take_while(|&&r| r == Some(other))
            .count();
        if (4..=6).contains(&count)
            && tail.get(skip + count) == Some(&Some(id))
            && groups.get(&other).is_some_and(|v| v.len() == count)
            && nodes[skip + count].left >= (op.sym.0 + op.sym.1) * 0.5
            && nodes[skip + count].top <= op.bottom
            && equation_limit(op, &nodes[skip..skip + count])
        {
            resume = i + 1 + skip + count;
            let lower = groups.remove(&other).expect("complete lower row");
            groups.get_mut(&id).expect("operator row").extend(lower);
        }
    }
}

// A short k = 1 row can be almost as tall as the operator. Require
// two bars between operands and overlap with the operator itself.
fn equation_limit(op: Unit, row: &[Node]) -> bool {
    let h = op.bottom - op.top;
    let (left, right) = op.sym;
    let w = right - left;
    row.iter().all(|a| {
        a.top > op.bottom
            && a.bottom <= op.bottom + 1.25 * h
            && a.h() < h
            && a.left >= left - 1.25 * w
            && a.right <= right + 0.5 * w
    }) && row[1..row.len() - 1].windows(2).any(|p| {
        let (a, b) = (p[0], p[1]);
        let delta = (a.y() - b.y()).abs();
        a.flat()
            && b.flat()
            && a.w() >= 0.15 * h
            && b.w() >= 0.15 * h
            && a.right.min(b.right) - a.left.max(b.left) >= 0.5 * a.w().max(b.w())
            && (0.05 * h..=0.4 * h).contains(&delta)
            && row[0].x() < a.left
            && row[row.len() - 1].x() > a.right
            && row[row.len() - 1].x() >= left
            && row[0].x() <= right
    })
}

// A dotted, cursive function followed by an operand, a two-stroke
// right arrow and a target. Stop at the first return to the main row.
fn arrow_limit(op: Node, tail: &[Node]) -> Option<usize> {
    let dot = *tail.first()?;
    let h = op.h();
    if op.w() < 1.2 * h
        || op.length < 2.2 * op.w()
        || dot.w().max(dot.h()) > 0.1 * h
        || dot.x() <= op.left
        || dot.x() >= op.right
        || dot.y() <= op.top
        || dot.y() >= op.y()
    {
        return None;
    }
    let n = tail[1..]
        .iter()
        .take(8)
        .take_while(|a| a.top > op.bottom)
        .count();
    if !(4..=7).contains(&n) || tail.get(1 + n)?.left < op.x() {
        return None;
    }
    let lower = &tail[1..=n];
    let below = lower.iter().all(|a| {
        a.bottom <= op.bottom + 0.85 * h
            && a.left >= op.left - 0.3 * h
            && a.right <= op.right + 0.3 * h
    });
    let arrow = lower[1..n - 1].windows(2).any(|p| {
        let (a, b) = (p[0], p[1]);
        let w = a.w();
        (0.2 * h..=0.6 * h).contains(&w)
            && a.h() <= 0.5 * w
            && (0.2 * w..=0.75 * w).contains(&b.w())
            && (0.1 * w..=0.6 * w).contains(&b.h())
            && (b.right - a.right).abs() <= 0.2 * w
            && (b.top - a.bottom).abs() <= 0.2 * w
            && lower[0].x() < a.left
            && lower[n - 1].x() > a.right
    });
    (below && arrow).then_some(n + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_windows_cannot_claim_the_same_strokes_twice() {
        let node = |left, right, top, bottom| Node {
            left,
            right,
            top,
            bottom,
            length: 100.,
            ..Node::default()
        };
        // Two plausible dotted operators with a shared arrow. The
        // earlier window encloses the other operator and its return.
        let nodes = vec![
            node(0., 32., 0., 20.),
            node(12., 12., 5., 5.),
            node(0., 12.5, 21., 30.),
            node(6., 6., 23., 23.),
            node(1., 5., 31., 36.),
            node(9., 13., 32., 33.),
            node(11., 13., 33., 34.),
            node(14., 15., 31., 36.),
            node(24., 26., 22., 29.),
            node(36., 41., 5., 15.),
        ];
        assert_eq!(arrow_limit(nodes[0], &nodes[1..]), Some(8));
        assert_eq!(arrow_limit(nodes[2], &nodes[3..]), Some(5));
        let units: Vec<_> = nodes.iter().map(|&a| Unit::of(a, 10.)).collect();
        let indices: Vec<_> = (0..nodes.len()).map(Some).collect();
        let g = Graph {
            nodes,
            height: 10.,
            neighbours: vec![],
            overflow: false,
            local: vec![10.; 10],
        };
        let mut groups = Groups::from([(0, vec![0, 2, 8, 9])]);
        recover(&g, &units, &indices, &[true], &mut groups);
        let mut ids = groups.remove(&0).unwrap();
        ids.sort_unstable();
        assert_eq!(ids, (0..10).collect::<Vec<_>>());
    }
}
