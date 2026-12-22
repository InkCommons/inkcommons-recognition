//! Bounded replay of named pairs with delayed fences, punctuation or name.
//! Keep storage in capture order. The permutation exists only during decoding.
use super::{fence, Fence, Frame, Ink, Node, Stroke};
use crate::math::MathCandidate;
use crate::page::late_comma::{detached, hook};
use inkcommons_math::Relation;
use std::collections::BTreeMap;

const MIN: usize = 6;
const MAX: usize = 11;

struct Order {
    ids: Vec<usize>,
    name: usize,
    comma: usize,
}

// Compare horizontal positions at the hook's height. Contact checks below
// still use the original segments, including the original pen lifts.
fn aligned_hook(frame: &Frame, a: Node, b: Node, stroke: &Stroke) -> bool {
    if !cfg!(feature = "math-coordinate-reserve") {
        return hook(a, b, stroke);
    }
    let Ok(mark) = Node::new(stroke) else {
        return false;
    };
    let at_mark = |mut body: Node| {
        let dx = frame.slope * (mark.y() - body.y());
        body.left += dx;
        body.right += dx;
        body
    };
    hook(at_mark(a), at_mark(b), stroke)
}

fn arrangement(nodes: &[Node], strokes: &[Stroke], fences: &[Option<Fence>]) -> Option<Order> {
    let n = nodes.len();
    let mut found = None;
    // The label has 1..4 strokes. Both digit bodies have one stroke.
    // Other than a sign on either digit, no extra strokes are allowed.
    for name in 1..=4.min(n - 5) {
        if n - name > 7 {
            continue;
        }
        for (l, r) in [(0, n - name - 1), (n - 2, n - 1), (name + 2, n - 1)] {
            let (Some(a), Some(b)) = (fences[l], fences[r]) else {
                continue;
            };
            let Some(frame) = Frame::new(a, b, nodes[l], nodes[r]) else {
                continue;
            };
            let label = if l == 0 { n - name..n } else { 0..name };
            if !frame.label(&nodes[label.clone()]) {
                continue;
            }
            let mut ids: Vec<_> = label.collect();
            ids.push(l);
            let mut inner: Vec<_> = (if l == 0 { 1..r } else { name..r })
                .filter(|&i| i != l)
                .collect();
            // The first two bodies may precede the entire punctuation block.
            if l == name + 2 {
                if nodes[name].flat()
                    || nodes[name + 1].flat()
                    || frame.u(nodes[name]) >= frame.u(nodes[name + 1])
                {
                    continue;
                }
                inner.sort_by(|&i, &j| frame.u(nodes[i]).total_cmp(&frame.u(nodes[j])));
            }
            let split = 1 + usize::from(nodes[inner[0]].flat());
            if !(split + 2..=split + 3).contains(&inner.len()) {
                continue;
            }
            let left = inner[split - 1];
            let right = *inner.last()?;
            let mark = inner[split];
            if (l == name + 2 && (left != name || right != name + 1))
                || (inner.len() == split + 3 && !nodes[inner[split + 1]].flat())
                || !frame.pair(&inner.iter().map(|&i| nodes[i]).collect::<Vec<_>>())
                || !aligned_hook(&frame, nodes[left], nodes[right], &strokes[mark])
                || !detached(
                    &strokes[left],
                    &strokes[right],
                    &strokes[mark],
                    nodes[left].h().min(nodes[right].h()),
                )
            {
                continue;
            }
            if found.is_some() {
                return None;
            }
            ids.extend(inner);
            ids.push(r);
            found = Some(Order {
                ids,
                name,
                comma: name + 1 + split,
            });
        }
    }
    found
}

// Only propose a new region in unclaimed ink. Prefer a complete multi-stroke
// label to a shorter prefix. An existing formula always has priority.
pub(super) fn recover(
    ink: &Ink,
    nodes: &[Node],
    fences: &[Option<Fence>],
    units: &[Option<usize>],
    groups: &mut BTreeMap<usize, Vec<u32>>,
    mut next: usize,
) {
    let mut used: Vec<_> = units.iter().map(Option::is_none).collect();
    for &i in groups.values().flatten() {
        used[i as usize] = true;
    }
    let mut start = 0;
    while start + MIN <= nodes.len() {
        let room = used[start..].iter().take(MAX).take_while(|&&u| !u).count();
        let size = (MIN..=room).rev().find(|&len| {
            let span = start..start + len;
            arrangement(
                &nodes[span.clone()],
                &ink.strokes[span.clone()],
                &fences[span],
            )
            .is_some()
        });
        if let Some(len) = size {
            groups.insert(next, (start as u32..(start + len) as u32).collect());
            next += 1;
            start += len;
        } else {
            start += 1;
        }
    }
}

impl Order {
    // Every symbol must own the complete strokes in the corresponding slot.
    fn accepts(&self, c: &MathCandidate) -> bool {
        let n = self.ids.len();
        if !c.unassigned.is_empty()
            || c.symbols.len() != n - self.name + 1
            || c.relations.len() + 1 != c.symbols.len()
            || !c
                .relations
                .iter()
                .all(|e| e.relation == Relation::Right && e.child == e.parent + 1)
        {
            return false;
        }
        let mut slot = 0;
        for s in &c.symbols {
            let label = s.label.as_bytes();
            let valid = if slot == 0 {
                matches!(label, [b'A'..=b'Z'])
            } else if slot == self.name {
                label == b"("
            } else if slot == n - 1 {
                label == b")"
            } else if slot == self.comma {
                label == b","
            } else if slot == self.comma - 1 || slot == n - 2 {
                matches!(label, [b'0'..=b'9'])
            } else {
                label == b"-"
            };
            let count = if slot == 0 { self.name } else { 1 };
            if !valid
                || s.ink.len() != count
                || !s
                    .ink
                    .iter()
                    .enumerate()
                    .all(|(j, r)| r.stroke as usize == slot + j)
            {
                return false;
            }
            slot += count;
        }
        true
    }
}

// Conservatively keep even imperfect readings with a parenthesized pair.
fn can_replace(score: f64, best: f64, last: &str) -> bool {
    let pair = last
        .split_once('(')
        .and_then(|(_, rest)| rest.split_once(','))
        .is_some_and(|(_, rest)| rest.contains(')'));
    score > best && !pair
}

pub(in crate::page) fn replay(
    ink: &Ink,
    strokes: &[u32],
    list: &mut Vec<MathCandidate>,
    decode: impl FnOnce(&[u32]) -> Option<MathCandidate>,
) {
    if !(MIN..=MAX).contains(&strokes.len())
        || list.len() > 16
        || (list.len() == 16 && !cfg!(feature = "math-coordinate-reserve"))
    {
        return;
    }
    let Ok(nodes) = ink
        .strokes
        .iter()
        .map(Node::new)
        .collect::<Result<Vec<_>, _>>()
    else {
        return;
    };
    let fences: Vec<_> = ink
        .strokes
        .iter()
        .zip(&nodes)
        .map(|(s, &b)| fence(s, b))
        .collect();
    let Some(order) = arrangement(&nodes, &ink.strokes, &fences) else {
        return;
    };
    let page: Vec<_> = order.ids.iter().map(|&i| strokes[i]).collect();
    let Some(mut c) = decode(&page) else { return };
    if !order.accepts(&c) || list.iter().any(|old| old.latex == c.latex) {
        return;
    }
    for r in c.symbols.iter_mut().flat_map(|s| &mut s.ink) {
        r.stroke = order.ids[r.stroke as usize] as u32;
    }
    if list.len() == 16 {
        if !can_replace(c.score, list[0].score, &list[15].latex) {
            return;
        }
        list.pop();
        list.insert(0, c);
        return;
    }
    let slot = list.partition_point(|old| old.score >= c.score);
    list.insert(slot, c);
}

#[cfg(all(test, feature = "math-coordinate-reserve"))]
mod tests {
    use super::*;
    use crate::Point;

    #[test]
    fn compare_a_delayed_mark_at_its_height_only() {
        let line = |x| Stroke {
            points: vec![Point::new(x, 0.), Point::new(x - 4., 10.)],
        };
        let a = Node::new(&line(4.)).unwrap();
        let b = Node::new(&line(11.)).unwrap();
        let mark = Stroke {
            points: vec![
                Point::new(1.7, 10.),
                Point::new(2.1, 9.),
                Point::new(0.9, 12.),
            ],
        };
        let mut frame = Frame {
            x: 0.,
            y: 5.,
            slope: -0.4,
            width: 2.,
            h: 12.,
        };
        assert!(!hook(a, b, &mark));
        assert!(aligned_hook(&frame, a, b, &mark));
        frame.slope = 0.;
        assert!(!aligned_hook(&frame, a, b, &mark));
    }

    #[test]
    fn protect_complete_coordinates_and_ties_at_capacity() {
        assert!(!can_replace(0.6, 0.6, "W 3 , I )"));
        assert!(!can_replace(0.5, 0.6, "W 3 , I )"));
        assert!(!can_replace(0.7, 0.6, "T ( 1 , - 3 )"));
        assert!(can_replace(0.7, 0.6, "W 3 , I )"));
    }
}
