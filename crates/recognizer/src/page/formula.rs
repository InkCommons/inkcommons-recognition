//! Whole-formula maths regions (#145). Seeds are signs that prose rarely
//! has: stacked fractions, relations in two strokes (`=`, `\approx`, `\leq`,
//! `\geq`), `+`, and `<` or `>` in one stroke. Each seed grows along its row
//! to the symbols beside it (the core of the row), up to a wide horizontal
//! gap. Scripts, limits and small marks then join the closest row core
//! within reach. Long cursive words never join, so a seed in prose stays a
//! small region instead of taking the whole line.
#[cfg(feature = "math-coordinate-pair")]
pub(super) mod coordinates;
#[cfg(feature = "math-operator-limits")]
mod limits;

use super::graph::{median, Graph, Node};
use super::{Kind, PageLayout};
use crate::{Ink, Stroke};
use std::collections::BTreeMap;

/// Largest horizontal gap inside a formula, in page heights.
const GAP: f64 = 2.;
/// Largest vertical offset of a joining symbol from the member that finds
/// it, in page heights: scripts and limits of small operators.
const REACH: f64 = 0.8;
/// Members within this offset extend the row further.
const CORE: f64 = 0.4;
/// Largest vertical gap between a large operator, a function name or a
/// fraction and a symbol stacked on it, in page heights.
const STACK: f64 = 0.5;
/// Largest gap between two symbols of one script, in page heights.
const SCRIPT: f64 = 0.5;
/// Rows searched around a symbol in step 2, in page heights: row scales
/// reach 2 page heights and tall operators are about that high.
const WINDOW: f64 = 6.;
/// Largest row of limits under or over a large operator, in symbols.
const LIMIT_SYMBOLS: usize = 4;

#[derive(Clone, Copy)]
struct Unit {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
    /// Vertical centre of the row the unit sits on.
    row: f64,
    seed: bool,
    /// A stacked fraction. Alone, it may be inline in prose: it grows only
    /// in a row with another seed.
    fraction: bool,
    word: bool,
    /// Reaches symbols stacked on it: limits, numerators, denominators.
    stack: bool,
    /// A large operator, tall and wide, or a function name such as `lim`:
    /// limits may be written under it.
    op: bool,
    /// A flat bar on the row centre: minus or an undetected fraction bar.
    bar: bool,
    /// Horizontal extent of the symbol, with the strokes written just
    /// before or after that overlap it: the three strokes of `\prod`.
    sym: (f64, f64),
}

impl Unit {
    fn of(a: Node, h: f64) -> Self {
        Self {
            left: a.left,
            right: a.right,
            top: a.top,
            bottom: a.bottom,
            row: a.y(),
            seed: false,
            fraction: false,
            // A long cursive run: a word longer than a function name.
            word: !a.flat() && a.w() > 4. * h && a.w() > 2.5 * a.h() && a.length > 2.2 * a.w(),
            // Large operators, and function names such as `lim`.
            stack: !a.flat() && (a.h() > 1.2 * h || (a.w() > 1.2 * h && a.length > 2.2 * a.w())),
            // Large operators and function names. Operators written in several
            // strokes are found with their neighbours below.
            op: !a.flat()
                && ((a.h() > 1.2 * h && a.w() > 0.9 * h && a.w() < 2. * h)
                    || (a.w() > 1.2 * h && a.length > 2.2 * a.w())),
            sym: (a.left, a.right),
            bar: a.flat() && a.w() >= 0.5 * h,
        }
    }

    fn join(&mut self, b: Self) {
        self.left = self.left.min(b.left);
        self.right = self.right.max(b.right);
        self.top = self.top.min(b.top);
        self.bottom = self.bottom.max(b.bottom);
        self.sym = (self.left, self.right);
    }

    fn gap(&self, b: &Self) -> f64 {
        (self.left.max(b.left) - self.right.min(b.right)).max(0.)
    }
}

/// A short straight stroke: horizontal when `across`, else vertical.
fn straight(a: Node, h: f64, across: bool) -> bool {
    let (long, short) = if across {
        (a.w(), a.h())
    } else {
        (a.h(), a.w())
    };
    // Slanted hands write stems and bars at an angle.
    let ratio = if across { 0.5 } else { 0.45 };
    long > 0.25 * h && long < 2.5 * h && short <= ratio * long && a.length <= 1.25 * a.chord
}

/// `<` or `>`: one stroke of two straight arms of similar length, whose
/// ends are on one side and whose vertex is on the other, half way down.
fn chevron(stroke: &Stroke, g: &Graph, i: usize, h: f64) -> bool {
    let a = g.nodes[i];
    let points = &stroke.points;
    if points.len() < 3 || !(0.3 * h..=1.2 * h).contains(&a.h()) || a.w() < 0.25 * h {
        return false;
    }
    let (first, last) = (points[0], points[points.len() - 1]);
    let opens_right = first.x as f64 > a.x();
    let (v, &vertex) = points
        .iter()
        .enumerate()
        .max_by(|(_, p), (_, q)| {
            let (p, q) = (p.x as f64, q.x as f64);
            if opens_right {
                q.total_cmp(&p)
            } else {
                p.total_cmp(&q)
            }
        })
        .expect("points");
    let d = |p: crate::Point, q: crate::Point| {
        (((p.x - q.x) as f64).powi(2) + ((p.y - q.y) as f64).powi(2)).sqrt()
    };
    let path = |s: &[crate::Point]| s.windows(2).map(|w| d(w[0], w[1])).sum::<f64>();
    let (arm, other) = (d(first, vertex), d(vertex, last));
    // Both arms straight: not the bowl of `B` or `D`.
    let arms = path(&points[..=v]) <= 1.1 * arm && path(&points[v..]) <= 1.1 * other;
    let side = |p: crate::Point| (p.x as f64 > a.x()) == opens_right;
    let middle = (vertex.y as f64 - a.y()).abs() <= 0.2 * a.h();
    // The arm of `k` or `K` meets its stem at the vertex.
    let (vx, vy) = (vertex.x as f64, vertex.y as f64);
    let stem = (i.saturating_sub(2)..(i + 3).min(g.nodes.len())).any(|j| {
        let b = g.nodes[j];
        j != i
            && b.h() > 0.
            && (b.left - 0.1 * h..=b.right + 0.1 * h).contains(&vx)
            && (b.top - 0.1 * h..=b.bottom + 0.1 * h).contains(&vy)
    });
    arms && !stem
        && side(first)
        && side(last)
        && middle
        && arm.min(other) >= 0.6 * arm.max(other)
        && a.length <= 1.15 * (arm + other)
        && ((first.y - last.y).abs() as f64) >= 0.7 * a.h()
}

/// A relation sign in two strokes of similar width, one above the other:
/// `=`, `\approx` or `\equiv` (two low strokes), `\leq` or `\geq` (an angle
/// over a bar).
fn relation(a: Node, b: Node, h: f64) -> bool {
    let overlap = a.right.min(b.right) - a.left.max(b.left);
    let similar = a.w().min(b.w()) >= 0.5 * a.w().max(b.w()) && overlap >= 0.6 * a.w().min(b.w());
    let low = |n: Node| n.w() > 0.25 * h && n.w() < 2.5 * h && n.h() <= 0.5 * n.w();
    let dy = (a.y() - b.y()).abs();
    let angle = a.w() < 1.5 * h && (0.25 * h..=1.2 * h).contains(&a.h()) && !low(a);
    similar
        && ((low(a) && low(b) && (0.08 * h..=0.8 * h).contains(&dy))
            || (angle
                && low(b)
                && b.length <= 1.25 * b.chord
                && (-0.1 * h..=0.5 * h).contains(&(b.y() - a.bottom))))
}

/// Whether the bars `i - 1` and `i` belong to a capital such as `E` or `F`:
/// a third bar written next to them, or a straight stem written just
/// before them that meets the left ends of both.
fn letter(g: &Graph, i: usize, h: f64) -> bool {
    let (a, b) = (g.nodes[i - 1], g.nodes[i]);
    let near = |j: usize| j < g.nodes.len() && j + 1 != i && j != i;
    let third = [i.wrapping_sub(2), i + 1]
        .into_iter()
        .filter(|&j| near(j))
        .any(|j| relation(g.nodes[j], a, h) || relation(b, g.nodes[j], h));
    let stem = (i.saturating_sub(4)..i - 1).any(|j| {
        let s = g.nodes[j];
        s.h() >= 0.6 * h
            && s.h() >= s.w()
            && s.length <= 1.25 * s.chord
            && [a, b]
                .iter()
                .all(|bar| (s.left - 0.05 * h..=s.right + 0.05 * h).contains(&bar.left))
            && s.top <= a.y().min(b.y()) + 0.1 * h
            && s.bottom >= a.y().max(b.y()) - 0.1 * h
            // The stem ends at a bar, unlike a `1` or `)` written before `=`.
            && ((s.top - a.y().min(b.y())).abs() <= 0.08 * h
                || (s.bottom - a.y().max(b.y())).abs() <= 0.08 * h)
    });
    third || stem
}

/// `+`: a horizontal and a vertical stroke of similar size crossing near
/// their middles.
fn plus(a: Node, b: Node, h: f64) -> bool {
    let cross = |bar: Node, stem: Node| {
        straight(bar, h, true)
            && straight(stem, h, false)
            && (0.5..=2.).contains(&(bar.w() / stem.h()))
            && (stem.top + 0.2 * stem.h()..=stem.bottom - 0.2 * stem.h()).contains(&bar.y())
            && (bar.left + 0.2 * bar.w()..=bar.right - 0.2 * bar.w()).contains(&stem.x())
    };
    cross(a, b) || cross(b, a)
}

/// The vertical gap between `b` and a large operator, function name or
/// fraction `a` it is stacked on, if within reach.
fn stacked(a: &Unit, b: &Unit, h: f64) -> Option<f64> {
    let x = (b.left + b.right) / 2.;
    let vertical = (b.top - a.bottom).max(a.top - b.bottom);
    (a.stack
        && (a.sym.0 - 0.1 * h..=a.sym.1 + 0.1 * h).contains(&x)
        && b.bottom - b.top <= 1.4 * h
        && vertical <= STACK * h)
        .then_some(vertical.max(0.))
}

/// Replace the fraction regions of `page` by whole-formula regions and mark
/// their strokes so that they leave text lines.
pub(super) fn formulas(ink: &Ink, g: &Graph, kinds: &mut [Kind], page: &mut PageLayout) {
    let h = g.height;
    let n = g.nodes.len();
    let mut drawing = vec![false; n];
    for &i in page.drawings.iter().flatten() {
        drawing[i as usize] = true;
    }
    // Units: a fraction, a two-stroke sign or one stroke.
    let mut units: Vec<Unit> = Vec::new();
    let mut members: Vec<Vec<u32>> = Vec::new();
    let mut unit_of: Vec<Option<usize>> = vec![None; n];
    for region in &page.math {
        let mut unit = Unit::of(g.nodes[region[0] as usize], h);
        for &i in region {
            unit.join(Unit::of(g.nodes[i as usize], h));
            unit_of[i as usize] = Some(units.len());
        }
        // Rows of a fraction meet at its bar, the widest flat member.
        let bar = region
            .iter()
            .map(|&i| g.nodes[i as usize])
            .filter(|a| a.flat())
            .max_by(|a, b| a.w().total_cmp(&b.w()))
            .unwrap_or(g.nodes[region[0] as usize]);
        unit.row = bar.y();
        unit.seed = true;
        unit.fraction = true;
        unit.word = false;
        unit.stack = true;
        unit.op = false;
        units.push(unit);
        members.push(region.clone());
    }
    let free = |i: usize, unit_of: &[Option<usize>]| {
        !ink.strokes[i].points.is_empty() && !drawing[i] && unit_of[i].is_none()
    };
    for i in 1..n {
        let (a, b) = (g.nodes[i - 1], g.nodes[i]);
        if free(i - 1, &unit_of)
            && free(i, &unit_of)
            && (plus(a, b, h) || (relation(a, b, h) && !letter(g, i, h)))
        {
            let mut unit = Unit::of(a, h);
            unit.join(Unit::of(b, h));
            unit.row = (a.y() + b.y()) / 2.;
            unit.seed = true;
            unit.word = false;
            unit.stack = false;
            unit.op = false;
            for j in [i - 1, i] {
                unit_of[j] = Some(units.len());
            }
            units.push(unit);
            members.push(vec![i as u32 - 1, i as u32]);
        }
    }
    for i in 0..n {
        if free(i, &unit_of) {
            unit_of[i] = Some(units.len());
            let a = g.nodes[i];
            let mut unit = Unit::of(a, h);
            let lo = i.saturating_sub(2);
            for (j, &b) in g.nodes.iter().enumerate().take(i + 3).skip(lo) {
                if !ink.strokes[j].points.is_empty()
                    && !drawing[j]
                    && b.left <= a.right
                    && b.right >= a.left
                    && b.top <= a.bottom + 0.2 * h
                    && b.bottom >= a.top - 0.2 * h
                {
                    unit.sym = (unit.sym.0.min(b.left), unit.sym.1.max(b.right));
                }
            }
            let w = unit.sym.1 - unit.sym.0;
            unit.op |= !a.flat() && a.h() > h && w > 0.8 * h && w < 2. * h;
            unit.seed = chevron(&ink.strokes[i], g, i, h);
            unit.stack |= unit.op;
            units.push(unit);
            members.push(vec![i as u32]);
        }
    }
    // Index units by row centre.
    let mut order: Vec<usize> = (0..units.len()).collect();
    order.sort_by(|&a, &b| units[a].row.total_cmp(&units[b].row));
    let near = |row: f64, reach: f64| {
        let lo = order.partition_point(|&u| units[u].row < row - reach);
        let hi = order.partition_point(|&u| units[u].row <= row + reach);
        &order[lo..hi]
    };
    let mut region: Vec<Option<usize>> = vec![None; units.len()];
    let mut parent: Vec<usize> = Vec::new();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    // 1. The core of each row: seeds and the symbols on their row, found
    // from member to member. Two seeds on one row share a region.
    // A row grows from a sign other than a fraction (`grows`, by root).
    let mut core = vec![false; units.len()];
    let mut grows: Vec<bool> = Vec::new();
    for s in 0..units.len() {
        if !units[s].seed || region[s].is_some() {
            continue;
        }
        let r = parent.len();
        parent.push(r);
        grows.push(!units[s].fraction);
        region[s] = Some(r);
        core[s] = true;
        let mut stack = vec![s];
        while let Some(m) = stack.pop() {
            let a = units[m];
            if a.fraction && !grows[r] {
                continue;
            }
            // Large symbols tolerate a larger offset, in proportion.
            let size = |u: &Unit| {
                if u.seed || u.bar {
                    h
                } else {
                    (u.bottom - u.top).clamp(h, 3. * h)
                }
            };
            let beside = near(a.row, 3. * CORE * h).iter().filter(|&&u| {
                let b = units[u];
                let s = size(&a).min(size(&b));
                !b.word
                    && (b.row - a.row).abs() <= CORE * s
                    && a.gap(&b) <= GAP * h
                    && (b.seed || b.bottom - b.top >= 0.3 * h || b.bar)
            });
            let found: Vec<usize> = beside.copied().collect();
            for u in found {
                if u == m {
                    continue;
                }
                match region[u] {
                    Some(other) => {
                        let (x, y) = (root(&mut parent, other), root(&mut parent, r));
                        if x != y {
                            // A lone fraction met by a growing row grows with it.
                            let reached = grows[y] && !grows[x];
                            parent[x] = y;
                            grows[y] |= grows[x];
                            if reached {
                                stack.push(u);
                            }
                        }
                    }
                    None => {
                        region[u] = Some(r);
                        core[u] = true;
                        stack.push(u);
                    }
                }
            }
        }
    }
    // The symbol size of each row: the median height of its core strokes.
    // Page height mixes rows and prose, and can be much smaller.
    let scales = |parent: &mut Vec<usize>| {
        let mut heights: BTreeMap<usize, Vec<f64>> = BTreeMap::new();
        for u in 0..units.len() {
            if core[u] && !units[u].seed {
                let r = root(parent, region[u].expect("core units have a region"));
                heights
                    .entry(r)
                    .or_default()
                    .push(units[u].bottom - units[u].top);
            }
        }
        heights
            .into_iter()
            .map(|(r, v)| (r, median(v).map_or(h, |m| m.clamp(h, 2. * h))))
            .collect::<BTreeMap<usize, f64>>()
    };
    // Limits written with a relation, such as `k = 1` under `\sum`, form a
    // small row of their own: join it to the large operator it sits on.
    let scale = scales(&mut parent);
    let mut rows: BTreeMap<usize, (Unit, usize)> = BTreeMap::new();
    for u in 0..units.len() {
        if core[u] {
            let r = root(&mut parent, region[u].expect("core units have a region"));
            let row = rows.entry(r).or_insert((units[u], 0));
            row.0.join(units[u]);
            row.1 += 1;
        }
    }
    for (&r, &(b, count)) in &rows {
        if count > LIMIT_SYMBOLS {
            continue;
        }
        for u in 0..units.len() {
            let a = units[u];
            let Some(other) = region[u].filter(|_| core[u] && a.op) else {
                continue;
            };
            let other = root(&mut parent, other);
            let s = scale.get(&other).copied().unwrap_or(h);
            if other != root(&mut parent, r)
                && a.bottom - a.top >= 1.2 * (b.bottom - b.top)
                && b.right.min(a.sym.1) - b.left.max(a.sym.0)
                    >= 0.5 * (b.right - b.left).min(a.sym.1 - a.sym.0)
                && (b.top - a.bottom).max(a.top - b.bottom) <= STACK * s
            {
                let x = root(&mut parent, r);
                parent[x] = other;
                grows[other] |= grows[x];
                break;
            }
        }
    }
    // 2. Every other symbol joins the closest core member within reach:
    // beside it on its row, as a script of a tall base, or stacked on a
    // large operator, function name or fraction. Symbols found in this pass
    // then reach their neighbours on their own row, for scripts of several
    // symbols. Distances are in the symbol size of the member's row.
    let scale = scales(&mut parent);
    let reach = |a: &Unit, b: &Unit, wide: bool, h: f64| -> Option<f64> {
        let dy = (b.row - a.row).abs();
        let gap = a.gap(b);
        let mut cost = None;
        if dy <= REACH * h && gap <= GAP * h && (wide || dy <= CORE * h && gap <= SCRIPT * h) {
            cost = Some(dy / h + 0.5 * gap / h);
        }
        // A script beside a tall base: `b^2`.
        if wide
            && gap <= SCRIPT * h
            && b.bottom - b.top <= a.bottom - a.top
            && (a.top - 0.4 * h..=a.bottom + 0.4 * h).contains(&b.row)
        {
            let script = 0.5 + gap / h;
            cost = Some(cost.map_or(script, |c: f64| c.min(script)));
        }
        if let Some(vertical) = stacked(a, b, h).filter(|_| wide) {
            let stacked = 0.5 + vertical / h;
            cost = Some(cost.map_or(stacked, |c: f64| c.min(stacked)));
        }
        cost
    };
    for pass in 0..2 {
        let mut found = Vec::new();
        for u in 0..units.len() {
            let b = units[u];
            if region[u].is_some() || b.word {
                continue;
            }
            let wide = pass == 0;
            let mut best: Option<(f64, usize)> = None;
            for &m in near(b.row, WINDOW * h) {
                let members = if wide { core[m] } else { region[m].is_some() };
                if !members {
                    continue;
                }
                let r = root(&mut parent, region[m].expect("members have a region"));
                // A lone fraction takes nothing: it may be inline in prose.
                if !grows[r] {
                    continue;
                }
                let s = scale.get(&r).copied().unwrap_or(h);
                if let Some(cost) = reach(&units[m], &b, wide, s) {
                    if best.is_none_or(|(c, _)| cost < c) {
                        best = Some((cost, m));
                    }
                }
            }
            if let Some((_, m)) = best {
                found.push((u, region[m]));
            }
        }
        for (u, r) in found {
            region[u] = r;
        }
    }
    let mut groups: BTreeMap<usize, Vec<u32>> = Default::default();
    for (u, r) in region.iter().enumerate() {
        if let Some(r) = *r {
            groups
                .entry(root(&mut parent, r))
                .or_default()
                .extend_from_slice(&members[u]);
        }
    }
    #[cfg(feature = "math-operator-limits")]
    limits::recover(g, &units, &unit_of, &grows, &mut groups);
    #[cfg(feature = "math-coordinate-pair")]
    coordinates::recover(ink, g, &unit_of, &mut groups, &page.math);
    page.math = groups
        .into_values()
        .map(|mut strokes| {
            strokes.sort_unstable();
            for &i in &strokes {
                kinds[i as usize] = Kind::Other;
            }
            strokes
        })
        .collect();
    page.math.sort();
}

#[cfg(test)]
mod tests {
    use crate::page::{analyze_page, PageOptions};
    use crate::{Ink, Point, Stroke};

    fn stroke(xy: &[(f32, f32)]) -> Stroke {
        Stroke {
            points: xy.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        }
    }

    /// A curved symbol 10 units high, the page height.
    fn body(x: f32, y: f32) -> Stroke {
        stroke(&[(x, y), (x + 3., y + 10.), (x + 8., y + 8.)])
    }

    fn bar(x: f32, y: f32, w: f32) -> Stroke {
        stroke(&[(x, y), (x + w, y)])
    }

    /// `a + b = c` from `x`, with `y` as the top of the row.
    fn row(x: f32, y: f32) -> Vec<Stroke> {
        vec![
            body(x, y),
            bar(x + 12., y + 5., 8.),
            stroke(&[(x + 16., y + 1.), (x + 16., y + 9.)]),
            body(x + 24., y),
            bar(x + 36., y + 3.5, 7.),
            bar(x + 36., y + 6.5, 7.),
            body(x + 47., y),
        ]
    }

    /// A long cursive word: much wider than high, and long.
    fn word(x: f32, y: f32) -> Stroke {
        let points: Vec<_> = (0..=24)
            .map(|k| (x + 2.5 * k as f32, y + if k % 2 == 0 { 10. } else { 0. }))
            .collect();
        stroke(&points)
    }

    #[test]
    fn a_formula_row_is_one_region() {
        let ink = Ink {
            strokes: row(0., 0.),
        };
        let page = analyze_page(&ink, PageOptions::default()).unwrap();
        assert_eq!(page.math, [(0..7).collect::<Vec<u32>>()]);
        assert!(page.lines.is_empty() && page.unresolved.is_empty());
    }

    #[test]
    fn scripts_join_their_row_and_rows_stay_apart() {
        let mut strokes = row(0., 0.);
        // `c^2`: a small raised symbol right after the last one.
        strokes.push(stroke(&[(56., -4.), (58., 2.), (61., 1.)]));
        strokes.extend(row(0., 18.));
        let ink = Ink { strokes };
        let page = analyze_page(&ink, PageOptions::default()).unwrap();
        assert_eq!(
            page.math,
            [(0..8).collect::<Vec<u32>>(), (8..15).collect::<Vec<u32>>()]
        );
    }

    #[test]
    fn limits_written_with_a_relation_join_their_operator() {
        // A tall, wide operator, then `= c` on its row, and `k = 1` under it
        // at script size.
        let strokes = vec![
            stroke(&[(0., -3.), (14., -3.), (5., 5.), (14., 13.), (0., 13.)]),
            body(18., 0.),
            bar(30., 3.5, 7.),
            bar(30., 6.5, 7.),
            body(41., 0.),
            stroke(&[(0., 15.), (2., 21.), (5., 20.)]),
            bar(6., 17., 4.),
            bar(6., 19., 4.),
            stroke(&[(12., 15.), (12., 21.)]),
        ];
        let ink = Ink { strokes };
        let page = analyze_page(&ink, PageOptions::default()).unwrap();
        assert_eq!(page.math, [(0..9).collect::<Vec<u32>>()]);
    }

    #[test]
    fn prose_and_capital_bars_are_not_maths() {
        // Words, then `E` as a stem and three bars: no seed.
        let strokes = vec![
            word(0., 0.),
            word(70., 0.),
            stroke(&[(140., 0.), (140., 10.)]),
            bar(140., 0., 6.),
            bar(140., 5., 5.),
            bar(140., 10., 6.),
            word(150., 0.),
        ];
        let ink = Ink { strokes };
        let page = analyze_page(&ink, PageOptions::default()).unwrap();
        assert!(page.math.is_empty(), "{:?}", page.math);
    }

    #[test]
    fn a_relation_in_prose_does_not_take_the_words() {
        // `word x = 2 word`: the words stay text.
        let mut strokes = vec![word(0., 0.)];
        strokes.extend([
            body(70., 0.),
            bar(82., 3.5, 7.),
            bar(82., 6.5, 7.),
            body(93., 0.),
        ]);
        strokes.push(word(106., 0.));
        let ink = Ink { strokes };
        let page = analyze_page(&ink, PageOptions::default()).unwrap();
        assert_eq!(page.math, [vec![1, 2, 3, 4]]);
        assert!(page.lines.iter().any(|l| l.strokes.contains(&0)));
        assert!(page.lines.iter().any(|l| l.strokes.contains(&5)));
    }
}
