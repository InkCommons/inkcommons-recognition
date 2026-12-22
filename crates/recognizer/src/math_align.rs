//! Forced alignment of a written formula to its reference layout (M8.11d).
//!
//! Real captures have a reference LaTeX but no stroke assignment. To train
//! the stroke model on them, every stroke is given to one reference symbol:
//!
//! 1. Segmentation: the stroke pairs are merged by decreasing merge
//!    probability of the pair model (no threshold) until there are as many
//!    groups as reference symbols, each of at most [`SYMBOL_MAX_STROKES`]
//!    strokes.
//! 2. Assignment: groups and reference symbols are matched one to one by
//!    minimum cost (Hungarian method). The cost of a group for a symbol is
//!    the negative log probability of the symbol's label from the context
//!    model, plus a small penalty for the distance between the group's
//!    writing rank and the symbol's reading rank, so that equal labels keep
//!    their order.
//! 3. Local search: a stroke moves to the group of a candidate neighbour
//!    while that lowers the total cost: pair consistency (negative log
//!    probability of merge within groups and of no merge across them), the
//!    assignment cost, and [`LAYOUT_PENALTY`] per implausible relation.
//! 4. Check: every reference relation must be plausible between the boxes
//!    of the two groups (right of, above, below, inside...). An alignment
//!    with any implausible relation is rejected.
//!
//! The context model's probabilities only order the choices: a label the
//! model gives under 1% can still be assigned when the segmentation and the
//! layout agree, which is what training on real ink needs.

use crate::math::{MathRelation, MathTruth, MathTruthSymbol};
use crate::symbol::SYMBOL_MAX_STROKES;
use crate::symbol_mlp::{StrokeModel, StrokeModelError};
use crate::{Ink, InkRange};
use inkcommons_math::{LabelGraph, Relation};
use std::collections::BTreeMap;

/// Floor of a label probability in the assignment cost.
const FLOOR: f32 = 1e-6;
/// Weight of the order penalty, for a full reversal of the order.
pub const ORDER_WEIGHTS: [f32; 2] = [2.0, 8.0];
/// Cost of one implausible reference relation in the local search.
pub const LAYOUT_PENALTY: f32 = 5.0;
/// Most improving moves of the local search.
pub const MAX_MOVES: usize = 400;

/// Why a formula could not be aligned.
#[derive(Clone, Debug, PartialEq)]
pub enum AlignError {
    /// Fewer strokes than reference symbols.
    TooFewStrokes,
    /// The candidate pairs cannot join the strokes into that few groups.
    TooFewMerges,
    /// Every assignment tried left a reference relation implausible.
    Layout {
        implausible: usize,
    },
    Model(String),
}

impl std::fmt::Display for AlignError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::TooFewStrokes => write!(f, "fewer strokes than symbols"),
            Self::TooFewMerges => write!(f, "too few candidate merges"),
            Self::Layout { implausible } => write!(f, "{implausible} implausible relations"),
            Self::Model(e) => write!(f, "{e}"),
        }
    }
}

impl From<StrokeModelError> for AlignError {
    fn from(e: StrokeModelError) -> Self {
        Self::Model(e.to_string())
    }
}

/// An accepted alignment: the truth, ready for a maths annotation, and the
/// mean probability the context model gave the assigned labels.
#[derive(Clone, Debug, PartialEq)]
pub struct Alignment {
    pub truth: MathTruth,
    pub mean_label_probability: f32,
    /// Assigned labels the context model gave under 1%.
    pub unlikely_labels: usize,
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Join strokes by decreasing merge probability into exactly `m` groups,
/// each group sorted, groups ordered by their first stroke.
fn segment(n: usize, m: usize, merges: &[(f32, u32, u32)]) -> Option<Vec<Vec<u32>>> {
    let mut parent: Vec<usize> = (0..n).collect();
    let mut size = vec![1usize; n];
    let mut groups = n;
    for &(_, a, b) in merges {
        if groups == m {
            break;
        }
        let (ra, rb) = (find(&mut parent, a as usize), find(&mut parent, b as usize));
        if ra == rb || size[ra] + size[rb] > SYMBOL_MAX_STROKES {
            continue;
        }
        let (keep, drop) = (ra.min(rb), ra.max(rb));
        parent[drop] = keep;
        size[keep] += size[drop];
        groups -= 1;
    }
    if groups != m {
        return None;
    }
    let mut out: Vec<Vec<u32>> = Vec::new();
    let mut root_of = std::collections::BTreeMap::new();
    for i in 0..n {
        let r = find(&mut parent, i);
        let k = *root_of.entry(r).or_insert_with(|| {
            out.push(Vec::new());
            out.len() - 1
        });
        out[k].push(i as u32);
    }
    Some(out)
}

/// Minimum-cost perfect matching of a square cost matrix (rows to columns),
/// by the Hungarian method. Returns the column of each row.
pub fn hungarian(cost: &[Vec<f32>]) -> Vec<usize> {
    let n = cost.len();
    let inf = f64::INFINITY;
    let (mut u, mut v) = (vec![0f64; n + 1], vec![0f64; n + 1]);
    let (mut p, mut way) = (vec![0usize; n + 1], vec![0usize; n + 1]);
    for i in 1..=n {
        p[0] = i;
        let mut j0 = 0;
        let mut minv = vec![inf; n + 1];
        let mut used = vec![false; n + 1];
        loop {
            used[j0] = true;
            let (i0, mut delta, mut j1) = (p[j0], inf, 0);
            for j in 1..=n {
                if !used[j] {
                    let cur = f64::from(cost[i0 - 1][j - 1]) - u[i0] - v[j];
                    if cur < minv[j] {
                        minv[j] = cur;
                        way[j] = j0;
                    }
                    if minv[j] < delta {
                        delta = minv[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=n {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    let mut column = vec![0; n];
    for j in 1..=n {
        if p[j] > 0 {
            column[p[j] - 1] = j - 1;
        }
    }
    column
}

#[derive(Clone, Copy, Debug)]
struct Box2 {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

impl Box2 {
    fn cx(&self) -> f32 {
        (self.x0 + self.x1) / 2.
    }
    fn cy(&self) -> f32 {
        (self.y0 + self.y1) / 2.
    }
}

fn bounds(ink: &Ink, strokes: &[u32], group: &[u32]) -> Box2 {
    let mut b = Box2 {
        x0: f32::INFINITY,
        y0: f32::INFINITY,
        x1: f32::NEG_INFINITY,
        y1: f32::NEG_INFINITY,
    };
    for &s in group {
        for p in &ink.strokes[strokes[s as usize] as usize].points {
            b.x0 = b.x0.min(p.x);
            b.y0 = b.y0.min(p.y);
            b.x1 = b.x1.max(p.x);
            b.y1 = b.y1.max(p.y);
        }
    }
    b
}

/// Whether `child` can stand in `relation` to `parent`, y increasing
/// downwards, with a tolerance of `tol` ink units.
fn plausible(relation: Relation, parent: &Box2, child: &Box2, tol: f32) -> bool {
    match relation {
        Relation::Right => child.cx() > parent.cx() - tol && child.x1 > parent.x1 - tol,
        Relation::Sup => child.cy() < parent.cy() + tol && child.cx() > parent.cx() - tol,
        Relation::Sub => child.cy() > parent.cy() - tol && child.cx() > parent.cx() - tol,
        Relation::Above => child.cy() < parent.cy() + tol,
        Relation::Below => child.cy() > parent.cy() - tol,
        Relation::Inside => {
            child.cx() > parent.x0 - tol
                && child.cx() < parent.x1 + tol
                && child.cy() > parent.y0 - tol
                && child.cy() < parent.y1 + tol
        }
    }
}

/// The assignment of one segmentation and its cost.
struct Evaluated {
    total: f32,
    implausible: usize,
    group_of: Vec<usize>,
    probabilities: Vec<Vec<f32>>,
}

#[allow(clippy::too_many_arguments)]
fn assess(
    reference: &LabelGraph,
    groups: &[Vec<u32>],
    probabilities: Vec<Vec<f32>>,
    merges: &[(f32, u32, u32)],
    ink: &Ink,
    strokes: &[u32],
    tol: f32,
    weight: f32,
) -> Evaluated {
    let m = groups.len();
    let mut owner = vec![0usize; strokes.len()];
    for (g, group) in groups.iter().enumerate() {
        for &s in group {
            owner[s as usize] = g;
        }
    }
    let pair_cost: f32 = merges
        .iter()
        .map(|&(p, a, b)| {
            let p = p.clamp(FLOOR, 1. - FLOOR);
            if owner[a as usize] == owner[b as usize] {
                -p.ln()
            } else {
                -(1. - p).ln()
            }
        })
        .sum();
    // Writing rank of each group: by its first stroke.
    let mut by_first: Vec<usize> = (0..m).collect();
    by_first.sort_by_key(|&g| groups[g][0]);
    let mut rank = vec![0usize; m];
    for (r, &g) in by_first.iter().enumerate() {
        rank[g] = r;
    }
    let cost: Vec<Vec<f32>> = (0..m)
        .map(|g| {
            (0..m)
                .map(|s| {
                    let p = probabilities[g][reference.symbols[s].symbol.index()].max(FLOOR);
                    -p.ln() + weight * (rank[g] as f32 - s as f32).abs() / m as f32
                })
                .collect()
        })
        .collect();
    let symbol_of = hungarian(&cost);
    let label_cost: f32 = symbol_of.iter().enumerate().map(|(g, &s)| cost[g][s]).sum();
    let mut group_of = vec![0; m];
    for (g, &s) in symbol_of.iter().enumerate() {
        group_of[s] = g;
    }
    let boxes: Vec<Box2> = groups.iter().map(|g| bounds(ink, strokes, g)).collect();
    let implausible = reference
        .edges
        .iter()
        .filter(|e| {
            !plausible(
                e.relation,
                &boxes[group_of[e.parent]],
                &boxes[group_of[e.child]],
                tol,
            )
        })
        .count();
    Evaluated {
        total: pair_cost + label_cost + LAYOUT_PENALTY * implausible as f32,
        implausible,
        group_of,
        probabilities,
    }
}

/// `groups` with stroke `stroke` moved into the group of `to`, if that keeps
/// every group nonempty and within [`SYMBOL_MAX_STROKES`].
fn moved(groups: &[Vec<u32>], stroke: u32, to: u32) -> Option<Vec<Vec<u32>>> {
    let from_g = groups.iter().position(|g| g.contains(&stroke))?;
    let to_g = groups.iter().position(|g| g.contains(&to))?;
    if from_g == to_g || groups[from_g].len() < 2 || groups[to_g].len() >= SYMBOL_MAX_STROKES {
        return None;
    }
    let mut next = groups.to_vec();
    next[from_g].retain(|&s| s != stroke);
    next[to_g].push(stroke);
    next[to_g].sort_unstable();
    Some(next)
}

/// Align the region `strokes` of `ink` to `reference`, a layout graph whose
/// symbols are in reading order.
pub fn align(
    model: &StrokeModel,
    ink: &Ink,
    strokes: &[u32],
    reference: &LabelGraph,
) -> Result<Alignment, AlignError> {
    let (n, m) = (strokes.len(), reference.symbols.len());
    if m == 0 || n < m {
        return Err(AlignError::TooFewStrokes);
    }
    let (scale, pairs) = model.score_pairs(ink, strokes)?;
    let mut merges: Vec<(f32, u32, u32)> = pairs
        .iter()
        .map(|p| (p.probabilities[1], p.a, p.b))
        .collect();
    merges.sort_by(|x, y| y.0.total_cmp(&x.0).then((x.1, x.2).cmp(&(y.1, y.2))));
    let mut groups = segment(n, m, &merges).ok_or(AlignError::TooFewMerges)?;
    let tol = 0.15 * scale;
    let mut cache: BTreeMap<Vec<u32>, Vec<f32>> = BTreeMap::new();
    let mut evaluate = |groups: &[Vec<u32>], weight: f32| -> Result<Evaluated, AlignError> {
        let mut probabilities = Vec::with_capacity(m);
        for g in groups {
            if !cache.contains_key(g) {
                cache.insert(g.clone(), model.score_symbol(ink, strokes, g, scale)?);
            }
            probabilities.push(cache[g].clone());
        }
        Ok(assess(
            reference,
            groups,
            probabilities,
            &merges,
            ink,
            strokes,
            tol,
            weight,
        ))
    };
    // Local search with the first order weight.
    let mut current = evaluate(&groups, ORDER_WEIGHTS[0])?;
    for _ in 0..MAX_MOVES {
        let mut improved: Option<(Vec<Vec<u32>>, Evaluated)> = None;
        for &(_, a, b) in &merges {
            for (from, to) in [(a, b), (b, a)] {
                let Some(next) = moved(&groups, from, to) else {
                    continue;
                };
                let e = evaluate(&next, ORDER_WEIGHTS[0])?;
                let best = improved.as_ref().map_or(current.total, |(_, x)| x.total);
                if e.total < best - 1e-4 {
                    improved = Some((next, e));
                }
            }
        }
        match improved {
            Some((next, e)) => {
                groups = next;
                current = e;
            }
            None => break,
        }
    }
    let mut best = current;
    for &weight in &ORDER_WEIGHTS[1..] {
        if best.implausible == 0 {
            break;
        }
        let e = evaluate(&groups, weight)?;
        if e.implausible < best.implausible {
            best = e;
        }
    }
    let Evaluated {
        implausible,
        group_of,
        probabilities,
        ..
    } = best;
    if implausible > 0 {
        return Err(AlignError::Layout { implausible });
    }
    let mut total = 0.;
    let mut unlikely = 0;
    let symbols = reference
        .symbols
        .iter()
        .enumerate()
        .map(|(s, symbol)| {
            let g = group_of[s];
            let p = probabilities[g][symbol.symbol.index()];
            total += p;
            unlikely += usize::from(p < 0.01);
            MathTruthSymbol {
                label: symbol.symbol.latex().to_string(),
                ink: groups[g]
                    .iter()
                    .map(|&k| InkRange {
                        stroke: k,
                        start: 0,
                        end: ink.strokes[strokes[k as usize] as usize].points.len() as u32,
                    })
                    .collect(),
            }
        })
        .collect();
    let latex = reference
        .canonical_latex()
        .map_err(|e| AlignError::Model(e.to_string()))?;
    Ok(Alignment {
        truth: MathTruth {
            symbols,
            relations: reference
                .edges
                .iter()
                .map(|e| MathRelation {
                    parent: e.parent as u32,
                    child: e.child as u32,
                    relation: e.relation,
                })
                .collect(),
            latex,
        },
        mean_label_probability: total / m as f32,
        unlikely_labels: unlikely,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hungarian_finds_the_cheapest_matching() {
        let cost = vec![vec![4., 1., 3.], vec![2., 0., 5.], vec![3., 2., 2.]];
        let column = hungarian(&cost);
        assert_eq!(column, [1, 0, 2]);
        let mut seen = column.clone();
        seen.sort_unstable();
        assert_eq!(seen, [0, 1, 2]);
    }

    #[test]
    fn segmentation_stops_at_the_symbol_count() {
        let merges = [(0.9, 0, 1), (0.8, 2, 3), (0.1, 1, 2)];
        assert_eq!(segment(4, 2, &merges).unwrap(), [vec![0, 1], vec![2, 3]]);
        assert_eq!(
            segment(4, 3, &merges).unwrap(),
            [vec![0, 1], vec![2], vec![3]]
        );
        assert_eq!(segment(4, 1, &merges).unwrap(), [vec![0, 1, 2, 3]]);
        assert!(segment(4, 1, &merges[..2]).is_none());
    }

    #[test]
    fn relations_are_checked_against_boxes() {
        let b = |x0, y0, x1, y1| Box2 { x0, y0, x1, y1 };
        let base = b(0., 0., 10., 10.);
        assert!(plausible(Relation::Right, &base, &b(12., 0., 20., 10.), 1.));
        assert!(!plausible(
            Relation::Right,
            &base,
            &b(-12., 0., -2., 10.),
            1.
        ));
        assert!(plausible(Relation::Sup, &base, &b(11., -6., 15., -1.), 1.));
        assert!(!plausible(Relation::Sup, &base, &b(11., 8., 15., 14.), 1.));
        assert!(plausible(Relation::Below, &base, &b(0., 12., 10., 20.), 1.));
        assert!(plausible(Relation::Inside, &base, &b(3., 3., 6., 6.), 1.));
        assert!(!plausible(
            Relation::Inside,
            &base,
            &b(30., 3., 36., 6.),
            1.
        ));
    }
}
