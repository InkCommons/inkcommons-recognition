//! A bounded seed for a labelled pair written in reading order.
//! Work in the local slant of the two fences. Never grow into adjacent words.
use super::{Graph, Ink, Node, Stroke};
use std::collections::BTreeMap;

#[cfg(feature = "math-coordinate-order")]
pub(in crate::page) mod order;

#[derive(Clone, Copy)]
struct Fence {
    x: f64,
    slope: f64,
    opens: bool,
}

// Signed displacement from the chord distinguishes "(" from ")" even
// when both strokes slant left. Either pen direction is acceptable.
fn fence(stroke: &Stroke, b: Node) -> Option<Fence> {
    let a = stroke.points.first()?;
    let z = stroke.points.last()?;
    let dy = f64::from(z.y) - f64::from(a.y);
    let h = b.h();
    if h <= 0. || dy.abs() < 0.9 * h || b.w() > 0.85 * h || b.length > 1.65 * h {
        return None;
    }
    let slope = (f64::from(z.x) - f64::from(a.x)) / dy;
    let x = f64::from(a.x) + slope * (b.y() - f64::from(a.y));
    let mut lo = 0_f64;
    let mut hi = 0_f64;
    for p in &stroke.points {
        let d = (f64::from(p.x) - x - slope * (f64::from(p.y) - b.y())) / h;
        lo = lo.min(d);
        hi = hi.max(d);
    }
    if !(0.07..=0.35).contains(&hi.max(-lo)) || hi.min(-lo) > 0.04 {
        return None;
    }
    Some(Fence {
        x,
        slope,
        opens: -lo > hi,
    })
}

// A replay that would flatten a script or stack must explain this entire
// region, with the two fences at the positions supplied by the decoder.
#[cfg(feature = "math-comma-layout")]
pub(in crate::page) fn aligned_pair(ink: &Ink, open: usize, first: usize) -> Option<()> {
    let strokes = &ink.strokes;
    let nodes = strokes
        .iter()
        .map(Node::new)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let close = nodes.len().checked_sub(2)?;
    if !(1..=4).contains(&open)
        || !(open + 1..=open + 2).contains(&first)
        || !(first + 2..=first + 3).contains(&close)
    {
        return None;
    }
    let frame = Frame::new(
        fence(&strokes[open], nodes[open])?,
        fence(&strokes[close], nodes[close])?,
        nodes[open],
        nodes[close],
    )?;
    let a = nodes[first];
    let b = nodes[close - 1];
    let h = a.h().min(b.h());
    let mark = nodes[close + 1];
    if a.flat()
        || b.flat()
        || (a.top - b.top).abs() > 0.12 * h
        || (a.bottom - b.bottom).abs() > 0.12 * h
        || !frame.label(&nodes[..open])
    {
        return None;
    }
    for sign in nodes[open + 1..first]
        .iter()
        .chain(&nodes[first + 1..close - 1])
    {
        if !sign.flat() || (sign.gap(mark) <= 0.02 * h && sign.bottom + 0.02 * h >= mark.top) {
            return None;
        }
    }
    frame
        .late_pair(
            &nodes[open + 1..close],
            &strokes[open + 1..close],
            &strokes[close + 1],
            mark,
        )
        .then_some(())
}

struct Frame {
    x: f64,
    y: f64,
    h: f64,
    slope: f64,
    width: f64,
}

impl Frame {
    fn new(a: Fence, b: Fence, left: Node, right: Node) -> Option<Self> {
        let h = (left.h() + right.h()) / 2.;
        let slope = (a.slope + b.slope) / 2.;
        let width = (b.x - a.x - slope * (right.y() - left.y())) / h;
        if !a.opens
            || b.opens
            || (left.h() - right.h()).abs() > 0.25 * h
            || (left.y() - right.y()).abs() > 0.2 * h
            || (a.slope - b.slope).abs() > 0.3
            || !(0.9..=3.8).contains(&width)
        {
            return None;
        }
        Some(Self {
            x: a.x,
            y: left.y(),
            h,
            slope,
            width,
        })
    }

    fn u(&self, n: Node) -> f64 {
        (n.x() - self.x - self.slope * (n.y() - self.y)) / self.h
    }

    fn label(&self, nodes: &[Node]) -> bool {
        let mut top = f64::INFINITY;
        let mut bottom = f64::NEG_INFINITY;
        for &n in nodes {
            if !(-1.05..=-0.08).contains(&self.u(n))
                || n.w() > 1.25 * self.h
                || n.length > 4. * self.h
                || (n.y() - self.y).abs() > 0.61 * self.h
            {
                return false;
            }
            top = top.min(n.top);
            bottom = bottom.max(n.bottom);
        }
        (0.44..=1.15).contains(&((bottom - top) / self.h))
            && ((bottom + top) * 0.5 - self.y).abs() <= 0.23 * self.h
            && nodes.iter().any(|a| a.h() >= 0.4 * self.h)
    }

    fn entry(&self, nodes: &[Node], left: f64, right: f64) -> bool {
        let in_column = |n: Node| {
            let u = self.u(n);
            u > left + 0.025 && u < right - 0.025 && n.w() <= self.h && n.length <= 4. * self.h
        };
        if !nodes.iter().copied().all(in_column) {
            return false;
        }
        let (sign, body) = match nodes {
            [s, tail @ ..] if s.flat() => (Some(*s), tail),
            _ => (None, nodes),
        };
        let center = match body {
            [a] if (0.40..=1.05).contains(&(a.h() / self.h))
                && (a.y() - self.y).abs() <= 0.2 * self.h =>
            {
                *a
            }
            [a, bar, b]
                if bar.flat()
                    && bar.w() > 0.15 * self.h
                    && (bar.y() - self.y).abs() < 0.13 * self.h
                    && a.bottom < bar.y()
                    && b.top > bar.y()
                    && [a, b].iter().all(|n| {
                        (0.22..0.55).contains(&(n.h() / self.h))
                            && (self.u(**n) - self.u(*bar)).abs() < 0.2
                    }) =>
            {
                *bar
            }
            _ => return false,
        };
        sign.is_none_or(|s| {
            (0.12..=0.65).contains(&(s.w() / self.h))
                && self.u(s) + 0.1 < self.u(center)
                && (s.y() - self.y).abs() < 0.24 * self.h
        })
    }

    fn pair(&self, inner: &[Node]) -> bool {
        inner.iter().enumerate().any(|(i, &comma)| {
            let u = self.u(comma);
            (0.23..0.77).contains(&(u / self.width))
                && (0.065..0.32).contains(&(comma.h() / self.h))
                && comma.w() <= 0.25 * self.h
                && (0.08..0.61).contains(&((comma.y() - self.y) / self.h))
                && self.entry(&inner[..i], 0., u)
                && self.entry(&inner[i + 1..], u, self.width)
        })
    }

    // Test a late separator only when both entries are single bodies,
    // optionally signed. Keep the normal frame and column checks.
    #[cfg(feature = "math-late-comma")]
    fn late_pair(&self, inner: &[Node], strokes: &[Stroke], mark: &Stroke, comma: Node) -> bool {
        if !(2..=4).contains(&inner.len()) {
            return false;
        }
        let body = |nodes: &[Node]| match nodes {
            [n] if !n.flat() => Some(*n),
            [s, n] if s.flat() && !n.flat() => Some(*n),
            _ => None,
        };
        let split = 1 + usize::from(inner[0].flat());
        let (left, right) = inner.split_at(split);
        let (Some(a), Some(b)) = (body(left), body(right)) else {
            return false;
        };
        if !super::super::late_comma::hook(a, b, mark)
            || !super::super::late_comma::detached(
                &strokes[split - 1],
                &strokes[inner.len() - 1],
                mark,
                a.h().min(b.h()),
            )
        {
            return false;
        }
        let mut ordered = inner.to_vec();
        ordered.insert(split, comma);
        self.pair(&ordered)
    }
}

// Up to four label strokes, two fences, one comma and two entries
// of at most four strokes each. Only swallow a pre-existing region
// when it is exactly a three-stroke fraction in an entry.
pub(super) fn recover(
    ink: &Ink,
    g: &Graph,
    free: &[Option<usize>],
    groups: &mut BTreeMap<usize, Vec<u32>>,
    fractions: &[Vec<u32>],
) {
    let n = g.nodes.len();
    let mut owners = vec![None; n];
    for (&id, group) in groups.iter() {
        for &s in group {
            owners[s as usize] = Some(id);
        }
    }
    let mut starts = vec![false; n];
    for f in fractions {
        if let [a, b, c] = f[..] {
            if a + 1 == b && b + 1 == c {
                starts[a as usize] = true;
            }
        }
    }
    let fences: Vec<_> = ink
        .strokes
        .iter()
        .zip(&g.nodes)
        .map(|(s, &b)| fence(s, b))
        .collect();
    let mut resume = 0;
    let mut next = groups.last_key_value().map_or(0, |(id, _)| id + 1);
    for (l, first) in fences.iter().enumerate() {
        let Some(a) = first.filter(|a| a.opens) else {
            continue;
        };
        if l <= resume {
            continue;
        }
        let left = g.nodes[l];
        let min_span = if cfg!(feature = "math-late-comma") {
            3
        } else {
            4
        };
        for r in l + min_span..n.min(l + 11) {
            let Some(b) = fences[r].filter(|b| !b.opens) else {
                continue;
            };
            let Some(frame) = Frame::new(a, b, left, g.nodes[r]) else {
                continue;
            };
            let inner = &g.nodes[l + 1..r];
            let end = if frame.pair(inner) {
                r
            } else {
                #[cfg(not(feature = "math-late-comma"))]
                continue;
                #[cfg(feature = "math-late-comma")]
                {
                    if r + 1 == n
                        || !frame.late_pair(
                            inner,
                            &ink.strokes[l + 1..r],
                            &ink.strokes[r + 1],
                            g.nodes[r + 1],
                        )
                    {
                        continue;
                    }
                    r + 1
                }
            };
            let Some(start) =
                (resume.max(l.saturating_sub(4))..l).find(|&i| frame.label(&g.nodes[i..l]))
            else {
                continue;
            };
            if free[start..=end].iter().any(Option::is_none)
                || (end != r && owners[start..=end].iter().any(Option::is_some))
            {
                continue;
            }
            let mut replace = Vec::new();
            for id in owners[start..=r].iter().flatten() {
                if !replace.contains(id) {
                    replace.push(*id);
                }
            }
            if !replace.iter().all(|id| {
                let s = &groups[id];
                let i = *s.iter().min().unwrap() as usize;
                s.len() == 3
                    && i > l
                    && i + 2 < r
                    && starts[i]
                    && owners[i..i + 3].iter().all(|&o| o == Some(*id))
            }) {
                continue;
            }
            for id in replace {
                groups.remove(&id);
            }
            groups.insert(next, (start as u32..=end as u32).collect());
            next += 1;
            resume = end + 1;
            break;
        }
    }
    #[cfg(feature = "math-coordinate-order")]
    order::recover(ink, &g.nodes, &fences, free, groups, next);
}
