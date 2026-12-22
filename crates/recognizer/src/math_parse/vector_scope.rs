//! Experimental extent checks for right-pointing vector accents and paired fences.
use super::{Edge, Scores, Symbol};

type Bounds = (f32, f32, f32, f32);

/// Detect a leading pair only. A side has either one tall stroke or two
/// close, parallel strokes. Use relative distances so pen scale is irrelevant.
/// Preserve stroke order within each symbol, even for a closing side written first.
fn fences(bounds: &[Bounds], parts: &[Vec<u32>]) -> Option<(Vec<Vec<u32>>, usize)> {
    let h = bounds.iter().map(|b| b.3 - b.1).fold(0., f32::max);
    if h <= 0. {
        return None;
    }
    let centre = |i: usize| (bounds[i].0 + bounds[i].2) * 0.5;
    let mut bars: Vec<_> = bounds
        .iter()
        .enumerate()
        // A matched set of four lines can lean by about 30 degrees.
        .filter(|(_, b)| b.3 - b.1 >= 0.84 * h && b.2 - b.0 <= 0.58 * (b.3 - b.1))
        .map(|(i, _)| i)
        .collect();
    if !matches!(bars.len(), 2 | 4) {
        return None;
    }
    bars.sort_by(|&i, &j| centre(i).total_cmp(&centre(j)));
    let n = bars.len() / 2;
    // Keep the tighter limit on single bars to avoid accepting slashes.
    if n == 1 && bars.iter().any(|&i| bounds[i].2 - bounds[i].0 > 0.29 * h) {
        return None;
    }
    let a = bounds[bars[0]];
    if bars
        .iter()
        .any(|&i| (bounds[i].1 - a.1).abs() > 0.15 * h || (bounds[i].3 - a.3).abs() > 0.15 * h)
    {
        return None;
    }
    if n == 2 {
        let l = centre(bars[1]) - centre(bars[0]);
        let r = centre(bars[3]) - centre(bars[2]);
        if !(0.03 * h..=0.24 * h).contains(&l)
            || !(0.03 * h..=0.24 * h).contains(&r)
            || l.max(r) > 2. * l.min(r)
        {
            return None;
        }
    }
    let left = centre(bars[n - 1]);
    let right = centre(bars[n]);
    if right - left < 0.25 * h {
        return None;
    }
    let mut out: Vec<Vec<u32>> = bars
        .chunks_exact(n)
        .map(|s| {
            let mut v = s.iter().map(|&i| i as u32).collect::<Vec<_>>();
            v.sort_unstable();
            v
        })
        .collect();
    let mut tail = Vec::new();
    for part in parts {
        let mut body = Vec::new();
        let mut suffix = Vec::new();
        for &s in part {
            let i = s as usize;
            if bars.contains(&i) {
                continue;
            }
            let b = bounds[i];
            if b.0 > right + 0.02 * h {
                suffix.push(s);
            } else if b.0 > left && b.2 < right && b.1 >= a.1 - 0.1 * h && b.3 <= a.3 + 0.1 * h {
                body.push(s);
            } else {
                return None;
            }
        }
        if !body.is_empty() {
            out.push(body)
        }
        if !suffix.is_empty() {
            tail.push(suffix)
        }
    }
    let end = out.len();
    if end == 2 {
        return None;
    }
    out.extend(tail);
    Some((out, end))
}

pub(super) fn split(region: &super::Region, parts: &[Vec<u32>]) -> Option<(Vec<Vec<u32>>, usize)> {
    let mut boxes = Vec::new();
    for &s in region.strokes {
        let points = &region.ink.strokes[s as usize].points;
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in points {
            b = (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y))
        }
        boxes.push(b);
    }
    let result = fences(&boxes, parts)?;
    let mut slope = None;
    for side in &result.0[..2] {
        for &s in side {
            let pts = &region.ink.strokes[region.strokes[s as usize] as usize].points;
            let (a, b) = (pts.first()?, pts.last()?);
            let dy = b.y - a.y;
            let h = boxes[s as usize].3 - boxes[s as usize].1;
            let k = (b.x - a.x) / dy;
            if dy.abs() < 0.9 * h
                || slope.is_some_and(|prev: f32| (prev - k).abs() > 0.12)
                || pts
                    .iter()
                    .any(|p| (p.x - a.x - k * (p.y - a.y)).abs() > 0.065 * h)
            {
                return None;
            }
            slope.get_or_insert(k);
        }
    }
    Some(result)
}

/// Reuse the regular decoder on the enclosed groups and any continuation.
/// Never let a vector accent absorb a delimiter. The original symbol and
/// relation probabilities still determine the score for the complete reading.
pub(super) fn enclosed(
    groups: &mut [Group],
    scores: &Scores,
    banned: &[(usize, usize, Relation)],
    end: usize,
) -> Option<LabelGraph> {
    let mut local = groups.to_vec();
    let labels = if local[0].strokes.len() == 2 {
        [r"\lVert", r"\rVert"]
    } else {
        ["|", "|"]
    };
    for (g, label) in local.iter_mut().zip(labels) {
        let index = Symbol::from_latex(label)?.index();
        if index >= g.probabilities.len() {
            return None;
        }
        g.label = index;
    }
    let mut edges = Vec::new();
    for (range, anchor) in [(2..end, 0), (end..local.len(), 1)] {
        if range.is_empty() {
            continue;
        }
        let off = range.start;
        let inside = |i, j| range.contains(&i) && range.contains(&j);
        let sub = scores
            .iter()
            .filter(|&(&(i, j), _)| inside(i, j))
            .map(|(&(i, j), &p)| ((i - off, j - off), p))
            .collect();
        let skip = banned
            .iter()
            .filter(|&&(i, j, _)| inside(i, j))
            .map(|&(i, j, r)| (i - off, j - off, r))
            .collect();
        let (g, _) = super::layout_plain(&mut local[range], &sub, skip);
        let root = (0..g.symbols.len()).find(|&i| !g.edges.iter().any(|e| e.child == i))?;
        edges.push(Edge {
            parent: anchor,
            child: root + off,
            relation: Relation::Right,
        });
        if anchor == 0 {
            let mut last = root;
            while let Some(e) = g
                .edges
                .iter()
                .find(|e| e.parent == last && e.relation == Relation::Right)
            {
                last = e.child
            }
            edges.push(Edge {
                parent: last + off,
                child: 1,
                relation: Relation::Right,
            });
        }
        edges.extend(g.edges.into_iter().map(|e| Edge {
            parent: e.parent + off,
            child: e.child + off,
            relation: e.relation,
        }));
    }
    let g = super::graph(&local, edges);
    g.validate().ok()?;
    g.to_tree().ok()?;
    groups.clone_from_slice(&local);
    Some(g)
}
use super::{Group, LabelGraph, Relation};

/// Only move complete subtrees. An arrow owns the first glyph below it and
/// subsequent glyphs whose centres are covered by its horizontal span.
pub(super) fn repair(graph: &mut LabelGraph, groups: &[Group]) {
    let edge = |g: &LabelGraph, parent, relation| {
        g.edges
            .iter()
            .position(|e| e.parent == parent && e.relation == relation)
    };
    let centre = |i: usize| (groups[i].bounds.0 + groups[i].bounds.2) * 0.5;
    for (mark, group) in groups.iter().enumerate() {
        if graph.symbols[mark].symbol.latex() != r"\overrightarrow" {
            continue;
        }
        let Some(start) = edge(graph, mark, Relation::Below) else {
            continue;
        };
        let (left, _, tip, _) = group.bounds;
        let mut last = graph.edges[start].child;
        if tip <= left || !(left..=tip).contains(&centre(last)) {
            continue;
        }
        while let Some(link) = edge(graph, last, Relation::Right) {
            let child = graph.edges[link].child;
            if centre(child) <= tip {
                last = child;
                continue;
            }
            // If the mark already continues to the right, splice the
            // uncovered suffix before that continuation in visual order.
            if let Some(old) = edge(graph, mark, Relation::Right) {
                let mut end = child;
                while let Some(next) = edge(graph, end, Relation::Right) {
                    end = graph.edges[next].child;
                }
                if centre(end) >= centre(graph.edges[old].child) {
                    break;
                }
                graph.edges[old].parent = end;
            }
            graph.edges[link].parent = mark;
            break;
        }
        for r in [Relation::Sub, Relation::Sup] {
            if let Some(script) = edge(graph, last, r) {
                if centre(graph.edges[script].child) > tip && edge(graph, mark, r).is_none() {
                    graph.edges[script].parent = mark;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkcommons_math::{latex, LabelGraph};
    fn fixed(src: &str, spans: &[(f32, f32)]) -> String {
        let mut g = LabelGraph::from_tree(&latex::parse(src).unwrap());
        assert_eq!(spans.len(), g.symbols.len());
        let groups: Vec<_> = spans
            .iter()
            .map(|&(l, r)| super::super::Group {
                fence_end: None,
                strokes: vec![],
                probabilities: vec![],
                label: 0,
                left: l,
                bounds: (l, 0., r, 1.),
            })
            .collect();
        repair(&mut g, &groups);
        latex::canonical(&g.to_tree().unwrap())
    }
    #[test]
    fn stop_at_arrow_tip() {
        let spans = [(0., 2.), (0., 1.), (1., 2.), (3., 4.), (5., 6.)];
        assert_eq!(
            fixed(r"\overrightarrow{AB+c}", &spans),
            r"\overrightarrow { A B } + c"
        );
        assert_eq!(
            fixed(r"\overrightarrow{AB+}c", &spans),
            r"\overrightarrow { A B } + c"
        );
        assert_eq!(fixed(r"\overline{AB+c}", &spans), r"\overline { A B + c }");
    }
    #[test]
    fn distinguish_external_and_internal_indices() {
        let spans = [(0., 1.), (0., 1.), (1., 1.5)];
        assert_eq!(fixed(r"\vec{e_x}", &spans), r"\vec { e } _ { x }");
        assert_eq!(
            fixed(r"\vec{e_x}", &[(0., 2.), (0., 1.), (1., 1.5)]),
            r"\overrightarrow { e _ { x } }"
        );
    }
}

#[cfg(test)]
mod fence_tests {
    use super::*;
    #[test]
    fn slanted_norm() {
        let bar = |x| (x, 0.0, x + 0.5, 1.0);
        let bounds = [bar(0.), bar(0.1), (0.7, 0.2, 1.2, 0.8), bar(1.3), bar(1.4)];
        assert!(fences(&bounds, &[vec![0, 1, 2, 3, 4]]).is_some());
        assert!(fences(&bounds[1..4], &[vec![0, 1, 2]]).is_none());
    }
    #[test]
    fn only_matched_outer_fences() {
        let a = (0., 0., 0.01, 1.);
        let b = (0.1, 0., 0.11, 1.);
        let body = (0.3, 0.2, 0.7, 0.9);
        let c = (1., 0., 1.01, 1.);
        let d = (1.1, 0., 1.11, 1.);
        let suffix = (1.5, 0.3, 2., 0.7);
        let check = |bounds: &[_]| fences(bounds, &[(0..bounds.len() as u32).collect()]);
        assert_eq!(
            check(&[body, d, a, b, c, suffix]),
            Some((vec![vec![2, 3], vec![1, 4], vec![0], vec![5]], 3))
        );
        assert_eq!(
            check(&[a, body, c]),
            Some((vec![vec![0], vec![2], vec![1]], 3))
        );
        assert!(check(&[a, b, c, d]).is_none());
        assert!(check(&[a, b, body, c]).is_none());
        assert!(check(&[a, body, (1., 0.4, 1.05, 1.4)]).is_none());
        assert!(check(&[a, b, (0.2, -1., 0.8, 0.6), c, d]).is_none());
    }
}
