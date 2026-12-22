//! From stroke model scores to a maths result v1 (M8.9).
//!
//! 1. Candidate stroke pairs whose `merge` probability is above one half
//!    join their strokes into one symbol (union of the pairs).
//! 2. Each group is classified as a symbol in context.
//! 3. The relation probabilities of the stroke pairs between two groups
//!    are averaged per direction into symbol relation scores. Each group is
//!    also paired with the [`RIGHT_NEIGHBOURS`] nearest groups to its right
//!    that overlap it vertically, when no candidate stroke pair joins them:
//!    the stroke pair model then scores their two facing strokes. This
//!    reaches the next symbol of a row past limits and scripts.
//! 4. A layout tree is built greedily: relations are added by decreasing
//!    score when the child has no parent, no cycle forms and the
//!    vocabulary allows it (one child per slot, limits only on large
//!    operators, `Inside` only on roots, no corner and limit script on one
//!    side, a fraction bar takes no corner script). Unconnected parts are
//!    chained left to right with `Right`.
//! 5. A fraction bar with one part loses that relation, and a root without
//!    radicand takes its next label, until the tree is valid. If that
//!    fails, the symbols are read as one row from left to right.
//!
//! The candidate score is the geometric mean of the probabilities of its
//! decisions: each candidate stroke pair joined or not, each symbol label
//! and each relation. [`recognize_n`] adds other candidates that change one
//! uncertain decision of the best reading.

#[cfg(feature = "math-equation-row")]
mod equation_row;
#[cfg(feature = "fraction-scope")]
mod fraction_scope;
#[cfg(feature = "vector-scope")]
mod vector_scope;

use crate::math::{
    MathAlternative, MathCandidate, MathRecognition, MathRelation, MathSymbol, MATH_RESULT_VERSION,
};
use crate::stroke_graph::pair_labels;
use crate::symbol::SYMBOL_MAX_STROKES;
use crate::symbol_mlp::{PairScores, StrokeModel, StrokeModelError};
use crate::{Ink, InkRange, Model};
use inkcommons_math::{Edge, GraphError, GraphSymbol, LabelGraph, Relation, Symbol};
use std::collections::BTreeMap;

/// Alternatives kept per symbol.
pub const ALTERNATIVES: usize = 3;
/// Groups to the right paired with each group at symbol level.
pub const RIGHT_NEIGHBOURS: usize = 2;
/// Changes of the best reading tried for other candidates.
pub const VARIANTS: usize = 12;
/// Merges with a probability in `[UNCERTAIN, 1 - UNCERTAIN]` may be
/// reversed in other candidates.
pub const UNCERTAIN: f32 = 0.02;
/// Rescoring (M8.11c): labels kept per symbol when combining label changes,
/// and their probability floor.
pub const COMBINED_LABELS: usize = 3;
pub const COMBINED_FLOOR: f32 = 0.01;
/// Rescoring (M8.11c): combinations of label changes tried.
pub const COMBINATIONS: usize = 32;

/// Optional n-best rescoring with a LaTeX token prior (M8.11c). With it,
/// [`recognize_n_rescored`] also tries combinations of label changes of the
/// best reading, and ranks every reading by its score times the prior's
/// mean token probability to the power `weight`.
#[derive(Clone, Copy, Debug)]
pub struct Rescoring<'a> {
    pub prior: &'a crate::math_prior::LatexPrior,
    pub weight: f32,
}

/// Merge probability above which two strokes form one symbol.
pub const MERGE_THRESHOLD: f32 = 0.5;

/// A symbol hypothesis: region strokes, in writing order, and class
/// probabilities in vocabulary order.
#[derive(Clone, Debug)]
struct Group {
    #[cfg(feature = "vector-scope")]
    fence_end: Option<usize>,
    strokes: Vec<u32>,
    probabilities: Vec<f32>,
    /// Chosen class, an index into the vocabulary.
    label: usize,
    left: f32,
    /// Bounding box `(x0, y0, x1, y1)` of the group's ink.
    bounds: (f32, f32, f32, f32),
}

/// Directed relation scores between groups: `(parent, child)` to one
/// probability per relation, in [`Relation::ALL`] order.
type Scores = BTreeMap<(usize, usize), [f32; 6]>;

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Whether `symbol` may take `relation` given the relations it already has.
fn allowed(symbol: Symbol, relation: Relation, taken: &[bool; 6]) -> bool {
    let has = |r: Relation| taken[Relation::ALL.iter().position(|&x| x == r).unwrap()];
    if has(relation) {
        return false;
    }
    let latex = symbol.latex();
    // v2: a decoration takes its group on one side, and scripts.
    if let Some(body) = symbol.decorated_by() {
        return match relation {
            Relation::Right | Relation::Sup | Relation::Sub => true,
            r => r == body,
        };
    }
    let limits = matches!(latex, "\\sum" | "\\prod" | "\\lim") || symbol.is_integral();
    match relation {
        Relation::Right => true,
        Relation::Inside => latex == "\\sqrt",
        Relation::Above | Relation::Below if latex == "-" => {
            !has(Relation::Sup) && !has(Relation::Sub)
        }
        Relation::Sup | Relation::Sub if latex == "-" => {
            !has(Relation::Above) && !has(Relation::Below)
        }
        Relation::Above => (limits || latex == "\\sqrt") && !has(Relation::Sup),
        Relation::Below => limits && !has(Relation::Sub),
        Relation::Sup => !has(Relation::Above) || latex == "\\sqrt",
        Relation::Sub => !has(Relation::Below),
    }
}

fn slot(r: Relation) -> usize {
    Relation::ALL.iter().position(|&x| x == r).unwrap()
}

/// Greedy tree under the vocabulary constraints, skipping `banned` edges.
fn tree(groups: &[Group], scores: &Scores, banned: &[(usize, usize, Relation)]) -> Vec<Edge> {
    let n = groups.len();
    let symbols: Vec<Symbol> = groups
        .iter()
        .map(|g| Symbol::from_index(g.label).expect("vocabulary index"))
        .collect();
    let mut options: Vec<(f32, usize, usize, Relation)> = scores
        .iter()
        .flat_map(|(&(p, c), s)| {
            Relation::ALL
                .iter()
                .enumerate()
                .map(move |(k, &r)| (s[k], p, c, r))
        })
        .filter(|&(s, p, c, r)| s > 0. && !banned.contains(&(p, c, r)))
        .collect();
    options.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then((a.1, a.2, slot(a.3)).cmp(&(b.1, b.2, slot(b.3))))
    });
    let mut parent: Vec<Option<usize>> = vec![None; n];
    let mut taken = vec![[false; 6]; n];
    let mut edges = Vec::new();
    for (_, p, c, r) in options {
        if edges.len() + 1 >= n {
            break;
        }
        if parent[c].is_some() || !allowed(symbols[p], r, &taken[p]) {
            continue;
        }
        // No cycle: c must not be an ancestor of p.
        let mut at = Some(p);
        let mut cycle = false;
        while let Some(x) = at {
            if x == c {
                cycle = true;
                break;
            }
            at = parent[x];
        }
        if cycle {
            continue;
        }
        parent[c] = Some(p);
        taken[p][slot(r)] = true;
        edges.push(Edge {
            parent: p,
            child: c,
            relation: r,
        });
    }
    // Chain the remaining parts left to right, each after the last symbol of
    // the previous part's main row.
    let mut roots: Vec<usize> = (0..n).filter(|&i| parent[i].is_none()).collect();
    roots.sort_by(|&a, &b| groups[a].left.total_cmp(&groups[b].left).then(a.cmp(&b)));
    for pair in roots.windows(2) {
        let mut end = pair[0];
        while let Some(next) = edges
            .iter()
            .find(|e| e.parent == end && e.relation == Relation::Right)
            .map(|e| e.child)
        {
            end = next;
        }
        taken[end][slot(Relation::Right)] = true;
        edges.push(Edge {
            parent: end,
            child: pair[1],
            relation: Relation::Right,
        });
    }
    edges
}

fn graph(groups: &[Group], edges: Vec<Edge>) -> LabelGraph {
    LabelGraph {
        symbols: groups
            .iter()
            .map(|g| GraphSymbol {
                symbol: Symbol::from_index(g.label).expect("vocabulary index"),
                strokes: g.strokes.clone(),
                source: None,
            })
            .collect(),
        edges,
    }
}

/// Whether a class needs a group to be valid: the root sign and the v2
/// decorations.
fn takes_group(class: usize) -> bool {
    let symbol = Symbol::from_index(class).expect("vocabulary index");
    symbol.latex() == "\\sqrt" || symbol.decorated_by().is_some()
}

fn ranked(probabilities: &[f32]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..probabilities.len()).collect();
    order.sort_by(|&a, &b| {
        probabilities[b]
            .total_cmp(&probabilities[a])
            .then(a.cmp(&b))
    });
    order
}

/// A valid layout for the groups, adjusting labels and relations as in
/// step 5 of the module documentation.
fn layout(
    groups: &mut [Group],
    scores: &Scores,
    banned: Vec<(usize, usize, Relation)>,
) -> (LabelGraph, bool) {
    #[cfg(feature = "vector-scope")]
    if let Some(end) = groups.first().and_then(|g| g.fence_end) {
        if let Some(g) = vector_scope::enclosed(groups, scores, &banned, end) {
            return (g, false);
        }
    }
    layout_plain(groups, scores, banned)
}

fn layout_plain(
    groups: &mut [Group],
    scores: &Scores,
    mut banned: Vec<(usize, usize, Relation)>,
) -> (LabelGraph, bool) {
    for _ in 0..(2 * groups.len() + 4) {
        let g = graph(groups, tree(groups, scores, &banned));
        match g.validate().and_then(|_| g.to_tree().map(|_| ())) {
            Ok(()) => {
                #[cfg(feature = "vector-scope")]
                if g.symbols
                    .iter()
                    .any(|s| s.symbol.latex() == r"\overrightarrow")
                {
                    let mut alt = g.clone();
                    vector_scope::repair(&mut alt, groups);
                    if alt
                        .validate()
                        .and_then(|_| alt.to_tree().map(|_| ()))
                        .is_ok()
                    {
                        return (alt, false);
                    }
                }
                return (g, false);
            }
            Err(GraphError::IncompleteFraction { symbol }) => {
                banned.extend(
                    g.edges
                        .iter()
                        .filter(|e| {
                            e.parent == symbol
                                && matches!(e.relation, Relation::Above | Relation::Below)
                        })
                        .map(|e| (e.parent, e.child, e.relation)),
                );
            }
            Err(
                GraphError::MissingRadicand { symbol } | GraphError::MissingDecorated { symbol },
            ) => {
                let group = &mut groups[symbol];
                let current = group.label;
                group.label = ranked(&group.probabilities)
                    .into_iter()
                    .find(|&k| k != current && !takes_group(k))
                    .expect("more than one class");
            }
            Err(_) => break,
        }
    }
    // One row, left to right. Roots and decorations become their best
    // other label.
    for group in groups.iter_mut() {
        if takes_group(group.label) {
            group.label = ranked(&group.probabilities)
                .into_iter()
                .find(|&k| !takes_group(k))
                .expect("more than one class");
        }
    }
    let mut order: Vec<usize> = (0..groups.len()).collect();
    order.sort_by(|&a, &b| groups[a].left.total_cmp(&groups[b].left).then(a.cmp(&b)));
    let edges = order
        .windows(2)
        .map(|w| Edge {
            parent: w[0],
            child: w[1],
            relation: Relation::Right,
        })
        .collect();
    (graph(groups, edges), true)
}

/// Symbols as lists of region strokes: candidate pairs above the merge
/// threshold join their strokes, except the pairs in `flips`, whose
/// decision is reversed.
fn segment(n: usize, pairs: &[PairScores], flips: &[(u32, u32)]) -> Vec<Vec<u32>> {
    let mut parent: Vec<usize> = (0..n).collect();
    for pair in pairs {
        let merge = pair.probabilities[1] > MERGE_THRESHOLD;
        if merge != flips.contains(&(pair.a, pair.b)) {
            let (a, b) = (
                find(&mut parent, pair.a as usize),
                find(&mut parent, pair.b as usize),
            );
            parent[a.max(b)] = a.min(b);
        }
    }
    let mut members: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    for i in 0..n {
        let root = find(&mut parent, i);
        members.entry(root).or_default().push(i as u32);
    }
    // A group too large for the symbol features falls back to single strokes.
    members
        .into_values()
        .flat_map(|m| {
            if m.len() > SYMBOL_MAX_STROKES {
                m.into_iter().map(|s| vec![s]).collect()
            } else {
                vec![m]
            }
        })
        .collect()
}

/// Symbol scores of each group, kept across readings.
type Cache = BTreeMap<Vec<u32>, Vec<f32>>;

/// The groups of one segmentation and the relation scores between them.
fn build(
    model: &StrokeModel,
    region: &Region,
    parts: Vec<Vec<u32>>,
    cache: &mut Cache,
) -> Result<(Vec<Group>, Scores), StrokeModelError> {
    let Region {
        ink,
        strokes,
        scale,
        pairs,
    } = *region;
    let n = strokes.len();
    #[cfg(feature = "vector-scope")]
    let (parts, fence_end) = match model.vocabulary() {
        inkcommons_math::Version::V2 => match vector_scope::split(region, &parts) {
            Some((split, end)) => (split, Some(end)),
            None => (parts, None),
        },
        _ => (parts, None),
    };
    let mut owner = vec![0; n];
    let mut groups = Vec::with_capacity(parts.len());
    for (k, part) in parts.into_iter().enumerate() {
        for &s in &part {
            owner[s as usize] = k;
        }
        let probabilities = match cache.get(&part) {
            Some(p) => p.clone(),
            None => {
                let p = model.score_symbol(ink, strokes, &part, scale)?;
                cache.insert(part.clone(), p.clone());
                p
            }
        };
        let bounds = part
            .iter()
            .flat_map(|&s| &ink.strokes[strokes[s as usize] as usize].points)
            .fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| {
                (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y))
            });
        groups.push(Group {
            #[cfg(feature = "vector-scope")]
            fence_end,
            label: ranked(&probabilities)[0],
            strokes: part,
            probabilities,
            left: bounds.0,
            bounds,
        });
    }
    let labels = pair_labels();
    debug_assert_eq!(labels.len(), 2 + 2 * Relation::ALL.len());
    let mut sums: BTreeMap<(usize, usize), ([f32; 6], u32)> = BTreeMap::new();
    for pair in pairs {
        let (ga, gb) = (owner[pair.a as usize], owner[pair.b as usize]);
        if ga == gb {
            continue;
        }
        let p = &pair.probabilities;
        for (key, offset) in [((ga, gb), 2), ((gb, ga), 3)] {
            let entry = sums.entry(key).or_insert(([0.; 6], 0));
            for k in 0..6 {
                entry.0[k] += p[offset + 2 * k];
            }
            entry.1 += 1;
        }
    }
    let mut scores: Scores = sums
        .into_iter()
        .map(|(key, (sum, count))| (key, sum.map(|s| s / count as f32)))
        .collect();
    // Symbol-level neighbours to the right, scored by their facing strokes.
    let stroke_box = |s: u32| {
        ink.strokes[strokes[s as usize] as usize]
            .points
            .iter()
            .fold((f32::MAX, f32::MIN), |b, p| (b.0.min(p.x), b.1.max(p.x)))
    };
    for (p, gp) in groups.iter().enumerate() {
        let mut right: Vec<(f32, usize)> = groups
            .iter()
            .enumerate()
            .filter(|&(c, gc)| {
                c != p
                    && gc.bounds.0 >= (gp.bounds.0 + gp.bounds.2) / 2.
                    && gc.bounds.1 <= gp.bounds.3
                    && gc.bounds.3 >= gp.bounds.1
            })
            .map(|(c, gc)| (gc.bounds.0 - gp.bounds.2, c))
            .collect();
        right.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        for &(_, c) in right.iter().take(RIGHT_NEIGHBOURS) {
            if scores.contains_key(&(p, c)) {
                continue;
            }
            let a = *gp
                .strokes
                .iter()
                .max_by(|&&x, &&y| stroke_box(x).1.total_cmp(&stroke_box(y).1))
                .expect("non-empty group");
            let b = *groups[c]
                .strokes
                .iter()
                .min_by(|&&x, &&y| stroke_box(x).0.total_cmp(&stroke_box(y).0))
                .expect("non-empty group");
            let (first, second, forward) = if a < b { (a, b, true) } else { (b, a, false) };
            let probabilities = model.score_pair(ink, strokes, first, second, scale)?;
            // forward: p is written first, so "R" means p is the parent.
            let (to_c, to_p) = if forward { (2, 3) } else { (3, 2) };
            let mut down = [0.; 6];
            let mut up = [0.; 6];
            for k in 0..6 {
                down[k] = probabilities[to_c + 2 * k];
                up[k] = probabilities[to_p + 2 * k];
            }
            scores.insert((p, c), down);
            scores.entry((c, p)).or_insert(up);
        }
    }
    Ok((groups, scores))
}

/// The scored strokes of one region.
#[derive(Clone, Copy)]
struct Region<'a> {
    ink: &'a Ink,
    strokes: &'a [u32],
    scale: f32,
    pairs: &'a [PairScores],
}

/// One reading: its candidate and the decisions it can still change.
struct Reading {
    candidate: MathCandidate,
    groups: Vec<Group>,
    edges: Vec<(Edge, f32)>,
}

/// A contract candidate for a laid out reading. The score is the geometric
/// mean of the probabilities of every decision: each candidate pair joined
/// or not, each symbol label and each relation.
fn reading(
    region: &Region,
    groups: Vec<Group>,
    scores: &Scores,
    layout: &LabelGraph,
) -> Result<Reading, StrokeModelError> {
    let invalid = |_| StrokeModelError::Model("no valid layout");
    let canonical = layout.normalized().map_err(invalid)?;
    let mut owner = vec![usize::MAX; region.strokes.len()];
    for (k, g) in groups.iter().enumerate() {
        for &s in &g.strokes {
            owner[s as usize] = k;
        }
    }
    let mut logs = Vec::new();
    for pair in region.pairs {
        let p = pair.probabilities[1];
        let joined = owner[pair.a as usize] == owner[pair.b as usize];
        logs.push(if joined { p } else { 1. - p }.max(1e-9).ln());
    }
    for g in &groups {
        logs.push(g.probabilities[g.label].max(1e-9).ln());
    }
    let mut edges = Vec::new();
    for e in &layout.edges {
        let s = scores
            .get(&(e.parent, e.child))
            .map_or(1e-3, |s| s[slot(e.relation)]);
        logs.push(s.max(1e-9).ln());
        edges.push((*e, s));
    }
    let score = (logs.iter().sum::<f32>() / logs.len() as f32).exp();
    // Map each canonical symbol back to its group by its strokes.
    let by_strokes: BTreeMap<&[u32], &Group> =
        groups.iter().map(|g| (g.strokes.as_slice(), g)).collect();
    let symbols = canonical
        .symbols
        .iter()
        .map(|s| {
            let group = by_strokes[s.strokes.as_slice()];
            let chosen = group.probabilities[group.label];
            MathSymbol {
                label: s.symbol.latex().to_string(),
                score: f64::from(chosen),
                ink: group
                    .strokes
                    .iter()
                    .map(|&r| InkRange {
                        stroke: r,
                        start: 0,
                        end: region.ink.strokes[region.strokes[r as usize] as usize]
                            .points
                            .len() as u32,
                    })
                    .collect(),
                alternatives: ranked(&group.probabilities)
                    .into_iter()
                    .filter(|&k| k != group.label && group.probabilities[k] <= chosen)
                    .take(ALTERNATIVES)
                    .map(|k| MathAlternative {
                        label: Symbol::from_index(k).unwrap().latex().to_string(),
                        score: f64::from(group.probabilities[k]),
                    })
                    .collect(),
            }
        })
        .collect();
    let candidate = MathCandidate {
        score: f64::from(score),
        symbols,
        relations: canonical
            .edges
            .iter()
            .map(|e| MathRelation {
                parent: e.parent as u32,
                child: e.child as u32,
                relation: e.relation,
            })
            .collect(),
        latex: canonical.canonical_latex().map_err(invalid)?,
        mathml: canonical.mathml().map_err(invalid)?,
        unassigned: Vec::new(),
    };
    Ok(Reading {
        candidate,
        groups,
        edges,
    })
}

/// A change to the best reading.
#[derive(Clone, Copy, Debug)]
enum Change {
    /// Reverse the merge decision of a candidate pair.
    Merge(u32, u32),
    /// Give a group another label.
    Label(usize, usize),
    /// Forbid a relation of the tree.
    Relation(usize, usize, Relation),
}

/// Recognise one maths region with one candidate. See [`recognize_n`].
pub fn recognize(
    model: &StrokeModel,
    ink: &Ink,
    strokes: &[u32],
    id: &Model,
) -> Result<MathRecognition, StrokeModelError> {
    recognize_n(model, ink, strokes, id, 1)
}

/// Recognise one maths region: the strokes of `ink` listed in `strokes`, in
/// writing order. The result uses region stroke indices and holds up to `n`
/// candidates, best first.
///
/// Other candidates change one decision of the best reading: a merge whose
/// probability is between [`UNCERTAIN`] and its complement, a symbol label
/// for its next one, or a relation of the tree, which is then forbidden.
/// The [`VARIANTS`] changes with the smallest loss in log probability are
/// laid out again and scored like the best reading. Readings with the same
/// LaTeX and segmentation are kept once.
pub fn recognize_n(
    model: &StrokeModel,
    ink: &Ink,
    strokes: &[u32],
    id: &Model,
    n: usize,
) -> Result<MathRecognition, StrokeModelError> {
    recognize_n_rescored(model, ink, strokes, id, n, None)
}

/// Label changes of the best reading's groups, combined: up to
/// [`COMBINATIONS`] sets of changes with the smallest loss in log
/// probability, each group keeping its first [`COMBINED_LABELS`] labels
/// at or above [`COMBINED_FLOOR`].
fn combinations(groups: &[Group]) -> Vec<Vec<(usize, usize)>> {
    let mut beam: Vec<(f32, Vec<(usize, usize)>)> = vec![(0.0, Vec::new())];
    for (g, group) in groups.iter().enumerate() {
        let p = &group.probabilities;
        let options: Vec<usize> = ranked(p)
            .into_iter()
            .take(COMBINED_LABELS)
            .filter(|&k| k != group.label && p[k] >= COMBINED_FLOOR)
            .collect();
        if options.is_empty() {
            continue;
        }
        let mut next = beam.clone();
        for (loss, changes) in &beam {
            for &k in &options {
                let mut c = changes.clone();
                c.push((g, k));
                next.push((
                    loss + p[group.label].max(1e-9).ln() - p[k].max(1e-9).ln(),
                    c,
                ));
            }
        }
        next.sort_by(|a, b| a.0.total_cmp(&b.0));
        next.truncate(COMBINATIONS + 1);
        beam = next;
    }
    beam.into_iter()
        .map(|(_, c)| c)
        .filter(|c| c.len() > 1)
        .collect()
}

/// [`recognize_n`] with optional [`Rescoring`]. Without it, the result is
/// that of [`recognize_n`]. With it, candidate scores are the reading
/// score times the prior's mean token probability to the power `weight`,
/// so they stay in `[0, 1]` and rank the candidates.
pub fn recognize_n_rescored(
    model: &StrokeModel,
    ink: &Ink,
    strokes: &[u32],
    id: &Model,
    n: usize,
    rescoring: Option<&Rescoring>,
) -> Result<MathRecognition, StrokeModelError> {
    recognize_n_ranked(model, ink, strokes, id, n, rescoring, None)
}

/// [`recognize_n_rescored`] with an optional structure penalty: each
/// candidate score is multiplied by `penalty` to the power of its
/// [`crate::math_structure::violations`] before ranking (0 rejects any
/// candidate with a violation unless all have one: ties keep their order).
pub fn recognize_n_ranked(
    model: &StrokeModel,
    ink: &Ink,
    strokes: &[u32],
    id: &Model,
    n: usize,
    rescoring: Option<&Rescoring>,
    structure: Option<f32>,
) -> Result<MathRecognition, StrokeModelError> {
    recognize_n_checked(model, ink, strokes, id, n, rescoring, structure, None)
}

/// [`recognize_n_ranked`] with, after the structure penalty, an optional
/// syntax penalty applied the same way with
/// [`crate::math_structure::syntax_violations`] (0: a syntactic validity
/// filter, valid readings first).
///
/// With any ranking option, `n` limits the output after ranking. Without
/// one, a request for a single reading keeps the fast greedy path.
#[allow(clippy::too_many_arguments)]
pub fn recognize_n_checked(
    model: &StrokeModel,
    ink: &Ink,
    strokes: &[u32],
    id: &Model,
    n: usize,
    rescoring: Option<&Rescoring>,
    structure: Option<f32>,
    syntax: Option<f32>,
) -> Result<MathRecognition, StrokeModelError> {
    let (scale, pairs) = model.score_pairs(ink, strokes)?;
    let region = Region {
        ink,
        strokes,
        scale,
        pairs: &pairs,
    };
    let mut cache = Cache::new();
    let (mut groups, scores) = build(
        model,
        &region,
        segment(strokes.len(), &pairs, &[]),
        &mut cache,
    )?;
    let (graph, _) = layout(&mut groups, &scores, Vec::new());
    let best = reading(&region, groups, &scores, &graph)?;
    let mut readings = vec![best.candidate];
    if rescoring.is_some() {
        for changes in combinations(&best.groups) {
            let mut groups = best.groups.clone();
            for &(g, k) in &changes {
                groups[g].label = k;
            }
            let (graph, _) = layout(&mut groups, &scores, Vec::new());
            readings.push(reading(&region, groups, &scores, &graph)?.candidate);
        }
    }
    // Combinations omit single changes. Every ranker must also see those
    // variants, including competing segmentations and fraction scopes.
    if n > 1 || rescoring.is_some() || structure.is_some() || syntax.is_some() {
        let mut changes: Vec<(f32, Change)> = Vec::new();
        let loss = |a: f32, b: f32| a.max(1e-9).ln() - b.max(1e-9).ln();
        for pair in &pairs {
            let p = pair.probabilities[1];
            if (UNCERTAIN..=1. - UNCERTAIN).contains(&p) {
                changes.push((loss(p, 1. - p).abs(), Change::Merge(pair.a, pair.b)));
            }
        }
        for (g, group) in best.groups.iter().enumerate() {
            if let Some(&k) = ranked(&group.probabilities)
                .iter()
                .find(|&&k| k != group.label)
            {
                let p = &group.probabilities;
                changes.push((loss(p[group.label], p[k]), Change::Label(g, k)));
            }
        }
        for &(e, s) in &best.edges {
            changes.push((
                loss(s, 1. - s),
                Change::Relation(e.parent, e.child, e.relation),
            ));
        }
        changes.sort_by(|a, b| a.0.total_cmp(&b.0));
        for &(_, change) in changes.iter().take(VARIANTS) {
            let (mut groups, scores, banned) = match change {
                Change::Merge(a, b) => {
                    let parts = segment(strokes.len(), &pairs, &[(a, b)]);
                    let (g, s) = build(model, &region, parts, &mut cache)?;
                    (g, s, Vec::new())
                }
                Change::Label(g, k) => {
                    let mut groups = best.groups.clone();
                    groups[g].label = k;
                    (groups, scores.clone(), Vec::new())
                }
                Change::Relation(p, c, r) => (best.groups.clone(), scores.clone(), vec![(p, c, r)]),
            };
            let (graph, _) = layout(&mut groups, &scores, banned);
            readings.push(reading(&region, groups, &scores, &graph)?.candidate);
        }
        if let Some(r) = rescoring {
            rescore(&mut readings, r, &region);
        }
        if let Some(p) = structure {
            penalise(&mut readings, p, crate::math_structure::violations);
        }
        if let Some(p) = syntax {
            penalise(&mut readings, p, crate::math_structure::syntax_violations);
        }
        readings.sort_by(|a, b| b.score.total_cmp(&a.score));
    }
    // Deduplication cannot change the first reading.
    if n > 1 {
        let mut seen = std::collections::BTreeSet::new();
        readings.retain(|c| {
            let mut parts: Vec<Vec<u32>> = c
                .symbols
                .iter()
                .map(|s| s.ink.iter().map(|r| r.stroke).collect())
                .collect();
            parts.sort();
            seen.insert((c.latex.clone(), parts))
        });
    }
    readings.truncate(n);
    Ok(MathRecognition {
        version: MATH_RESULT_VERSION,
        vocabulary: model.vocabulary().name().to_string(),
        partial: false,
        model: id.clone(),
        candidates: readings,
    })
}

/// Multiply each score by the prior's mean token probability to the power
/// `weight`, best first.
fn rescore(readings: &mut [MathCandidate], r: &Rescoring, _region: &Region) {
    let factor = |c: &MathCandidate| (f64::from(r.weight) * r.prior.mean_log_prob(&c.latex)).exp();
    #[cfg(not(any(feature = "fraction-scope", feature = "math-equation-row")))]
    for c in readings.iter_mut() {
        c.score *= factor(c);
    }
    #[cfg(any(feature = "fraction-scope", feature = "math-equation-row"))]
    {
        let mut factors: Vec<_> = readings.iter().map(factor).collect();
        #[cfg(feature = "fraction-scope")]
        fraction_scope::limit(_region, readings, &mut factors);
        #[cfg(feature = "math-equation-row")]
        if r.weight > 0. {
            equation_row::limit(_region, readings, &mut factors);
        }
        for (c, f) in readings.iter_mut().zip(factors) {
            c.score *= f;
        }
    }
    readings.sort_by(|a, b| b.score.total_cmp(&a.score));
}

/// Multiply each score by `penalty` to the power of the candidate's
/// violations as `count` gives them, best first. With `penalty` 0, violating
/// candidates rank after every clean one but keep their relative order.
fn penalise(
    readings: &mut [MathCandidate],
    penalty: f32,
    count: fn(&inkcommons_math::LabelGraph) -> usize,
) {
    let v: Vec<usize> = readings
        .iter()
        .map(|c| count(&candidate_graph(c)))
        .collect();
    let mut keyed: Vec<(usize, MathCandidate)> =
        v.into_iter().zip(readings.iter().cloned()).collect();
    if penalty > 0. {
        for (k, c) in keyed.iter_mut() {
            c.score *= f64::from(penalty).powi(*k as i32);
        }
        keyed.sort_by(|a, b| b.1.score.total_cmp(&a.1.score));
    } else {
        keyed.sort_by(|a, b| {
            (a.0 > 0)
                .cmp(&(b.0 > 0))
                .then(b.1.score.total_cmp(&a.1.score))
        });
        // Keep the order through the later sort by score: clean first.
        let floor = keyed
            .iter()
            .filter(|x| x.0 == 0)
            .map(|x| x.1.score)
            .fold(f64::MAX, f64::min);
        for (k, c) in keyed.iter_mut() {
            if *k > 0 && floor < f64::MAX {
                c.score = c.score.min(floor) * 1e-6;
            }
        }
    }
    for (slot, (_, c)) in readings.iter_mut().zip(keyed) {
        *slot = c;
    }
}

/// The label graph of a candidate, with region stroke indices.
pub fn candidate_graph(candidate: &MathCandidate) -> LabelGraph {
    LabelGraph {
        symbols: candidate
            .symbols
            .iter()
            .map(|s| GraphSymbol {
                symbol: Symbol::from_latex(&s.label).expect("vocabulary label"),
                strokes: s.ink.iter().map(|r| r.stroke).collect(),
                source: None,
            })
            .collect(),
        edges: candidate
            .relations
            .iter()
            .map(|r| Edge {
                parent: r.parent as usize,
                child: r.child as usize,
                relation: r.relation,
            })
            .collect(),
    }
}

/// The label graph of the best candidate, with region stroke indices.
pub fn best_graph(result: &MathRecognition) -> Option<LabelGraph> {
    result.best().map(candidate_graph)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(label: &str, strokes: &[u32], left: f32) -> Group {
        let n = Symbol::all().count();
        let label = Symbol::from_latex(label).unwrap().index();
        let mut probabilities = vec![0.; n];
        probabilities[label] = 0.9;
        probabilities[(label + 1) % n] = 0.1;
        Group {
            #[cfg(feature = "vector-scope")]
            fence_end: None,
            strokes: strokes.to_vec(),
            probabilities,
            label,
            left,
            bounds: (left, 0., left + 0.5, 1.),
        }
    }

    fn scores(entries: &[((usize, usize), Relation, f32)]) -> Scores {
        let mut out = Scores::new();
        for &(key, r, p) in entries {
            out.entry(key).or_insert([0.; 6])[slot(r)] = p;
        }
        out
    }

    #[test]
    fn a_fraction_with_an_exponent() {
        // x^2 over y: bar 0, x 1, 2 2, y 3.
        let mut groups = vec![
            group("-", &[0], 0.),
            group("x", &[1], 0.),
            group("2", &[2], 1.),
            group("y", &[3], 0.),
        ];
        let s = scores(&[
            ((0, 1), Relation::Above, 0.9),
            ((0, 3), Relation::Below, 0.95),
            ((1, 2), Relation::Sup, 0.8),
            ((1, 2), Relation::Right, 0.15),
            ((0, 2), Relation::Above, 0.3),
            ((3, 2), Relation::Above, 0.2),
        ]);
        let (g, flat) = layout(&mut groups, &s, Vec::new());
        assert!(!flat);
        assert_eq!(g.canonical_latex().unwrap(), "\\frac { x ^ { 2 } } { y }");
    }

    #[test]
    fn a_bar_with_one_part_becomes_a_minus() {
        // "- y" where the model wrongly prefers y below the bar, and has no
        // numerator: the bar loses Below and y follows it.
        let mut groups = vec![group("-", &[0], 0.), group("y", &[1], 1.)];
        let s = scores(&[
            ((0, 1), Relation::Below, 0.6),
            ((0, 1), Relation::Right, 0.4),
        ]);
        let (g, flat) = layout(&mut groups, &s, Vec::new());
        assert!(!flat);
        assert_eq!(g.canonical_latex().unwrap(), "- y");
    }

    #[test]
    fn a_root_without_radicand_takes_another_label() {
        let mut groups = vec![group("\\sqrt", &[0], 0.), group("2", &[1], 1.)];
        let s = scores(&[((0, 1), Relation::Right, 0.9)]);
        let (g, _) = layout(&mut groups, &s, Vec::new());
        g.validate().unwrap();
        assert_ne!(
            groups[0].label,
            Symbol::from_latex("\\sqrt").unwrap().index()
        );
    }

    #[test]
    fn unconnected_parts_are_read_left_to_right() {
        let mut groups = vec![
            group("b", &[0], 5.),
            group("a", &[1], 0.),
            group("2", &[2], 1.),
        ];
        let s = scores(&[((1, 2), Relation::Sup, 0.9)]);
        let (g, flat) = layout(&mut groups, &s, Vec::new());
        assert!(!flat);
        assert_eq!(g.canonical_latex().unwrap(), "a ^ { 2 } b");
    }

    /// Zero weights give uniform scores: no merge, the first class for
    /// every stroke and no preferred relation. The result is still a valid
    /// maths result over the input strokes.
    /// A model declares the vocabulary of its context classes: v1 models
    /// keep working after v2 (ADR 0039).
    #[test]
    fn results_declare_the_model_vocabulary() {
        use crate::stroke_graph::{CONTEXT_FEATURES, PAIR_FEATURES};
        use crate::symbol_mlp::tests::export_with;
        use crate::symbol_mlp::{SymbolMlp, SYMBOL_MLP_ARCHITECTURE};
        use inkcommons_math::Version;
        let zero = |outputs: usize, inputs: usize, kind: &str| {
            export_with(
                &[(
                    outputs,
                    inputs,
                    vec![0.; outputs * inputs],
                    vec![0.; outputs],
                )],
                SYMBOL_MLP_ARCHITECTURE,
                "inkcommons-stroke-graph",
                &format!(r#","kind":"{kind}""#),
            )
        };
        let labels = pair_labels();
        let pair_text: String = labels.iter().map(|l| format!("{l}\n")).collect();
        let parts = |version: Version| {
            let symbol_text: String = version
                .symbols()
                .map(|s| format!("{}\n", s.latex()))
                .collect();
            (
                SymbolMlp::from_bytes(
                    &zero(labels.len(), PAIR_FEATURES, "pairs"),
                    pair_text.as_bytes(),
                )
                .unwrap(),
                SymbolMlp::from_bytes(
                    &zero(version.len(), CONTEXT_FEATURES, "context"),
                    symbol_text.as_bytes(),
                )
                .unwrap(),
            )
        };
        let model = |version: Version| {
            let (p, c) = parts(version);
            StrokeModel::new(p, c).unwrap()
        };
        let stroke = |x: f32| crate::Stroke {
            points: vec![crate::Point::new(x, 0.), crate::Point::new(x + 1., 1.)],
        };
        let ink = Ink {
            strokes: vec![stroke(0.), stroke(5.)],
        };
        let id = Model {
            id: "test".into(),
            version: "1".into(),
        };
        for version in Version::ALL {
            let m = model(version);
            assert_eq!(m.vocabulary(), version);
            let result = recognize_n(&m, &ink, &[0, 1], &id, 5).unwrap();
            assert_eq!(result.vocabulary, version.name());
            result.validate_for(&ink).unwrap();
        }
        // Members of an ensemble share one vocabulary.
        assert!(StrokeModel::ensemble(vec![parts(Version::V1), parts(Version::V2)]).is_err());
    }

    fn constant_model(labels: &[(&str, f32)]) -> StrokeModel {
        use crate::stroke_graph::{CONTEXT_FEATURES, PAIR_FEATURES};
        use crate::symbol_mlp::tests::export_with;
        use crate::symbol_mlp::{SymbolMlp, SYMBOL_MLP_ARCHITECTURE};
        let constant = |bias: Vec<f32>, inputs: usize, kind: &str| {
            let outputs = bias.len();
            export_with(
                &[(outputs, inputs, vec![0.; outputs * inputs], bias)],
                SYMBOL_MLP_ARCHITECTURE,
                "inkcommons-stroke-graph",
                &format!(r#","kind":"{kind}""#),
            )
        };
        let mut bias = vec![0.; Symbol::all().count()];
        for &(label, value) in labels {
            bias[Symbol::from_latex(label).unwrap().index()] = value;
        }
        let labels = pair_labels();
        let pair_text: String = labels.iter().map(|l| format!("{l}\n")).collect();
        let symbol_text: String = Symbol::all().map(|s| format!("{}\n", s.latex())).collect();
        StrokeModel::new(
            SymbolMlp::from_bytes(
                &constant(vec![0.; labels.len()], PAIR_FEATURES, "pairs"),
                pair_text.as_bytes(),
            )
            .unwrap(),
            SymbolMlp::from_bytes(
                &constant(bias, CONTEXT_FEATURES, "context"),
                symbol_text.as_bytes(),
            )
            .unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn one_ranked_candidate_matches_the_first_of_five() {
        use crate::math_prior::LatexPrior;
        let ink = Ink {
            strokes: vec![crate::Stroke {
                points: vec![crate::Point::new(0., 0.), crate::Point::new(1., 1.)],
            }],
        };
        let id = Model {
            id: "test".into(),
            version: "1".into(),
        };
        let prior = LatexPrior::build(["1"; 10]);
        let rank = Rescoring {
            prior: &prior,
            weight: 0.25,
        };
        // A single group has no multi-label combinations. The only way to
        // recover the runner-up is to rank the single-decision variants.
        for (first, rescoring, structure, syntax) in [
            ("7", Some(&rank), None, None),
            ("(", None, Some(0.), None),
            ("\\sin", None, None, Some(0.5)),
            ("+", Some(&rank), Some(0.), Some(0.)),
        ] {
            let model = constant_model(&[(first, 6.), ("1", 5.9)]);
            let greedy = recognize(&model, &ink, &[0], &id).unwrap();
            assert_eq!(greedy.best().unwrap().latex, first);
            let read = |n| {
                recognize_n_checked(&model, &ink, &[0], &id, n, rescoring, structure, syntax)
                    .unwrap()
            };
            let many = read(5);
            assert_eq!(many.best().unwrap().latex, "1");
            let one = read(1);
            one.validate_for(&ink).unwrap();
            assert_eq!(one.candidates, many.candidates[..1], "first label {first}");
        }
    }

    #[test]
    fn uniform_models_still_give_a_valid_reading() {
        let model = constant_model(&[]);
        let stroke = |x: f32| crate::Stroke {
            points: vec![crate::Point::new(x, 0.), crate::Point::new(x + 1., 1.)],
        };
        let ink = Ink {
            strokes: vec![stroke(0.), stroke(5.), stroke(2.), stroke(9.)],
        };
        let id = Model {
            id: "test".into(),
            version: "1".into(),
        };
        // Region of document strokes 3, 1 and 2, in that order.
        let result = recognize(&model, &ink, &[3, 1, 2], &id).unwrap();
        let region = Ink {
            strokes: [3, 1, 2].iter().map(|&s| ink.strokes[s].clone()).collect(),
        };
        result.validate_for(&region).unwrap();
        let best = result.best().unwrap();
        assert_eq!(best.symbols.len(), 3);
        assert!(best.score > 0. && best.score <= 1.);
        let graph = best_graph(&result).unwrap();
        assert_eq!(graph.canonical_latex().unwrap(), best.latex);

        // Several candidates: valid, best first, all different.
        let many = recognize_n(&model, &ink, &[3, 1, 2], &id, 5).unwrap();
        many.validate_for(&region).unwrap();
        assert!(many.candidates.len() > 1 && many.candidates.len() <= 5);
        assert!(many.candidates.windows(2).all(|w| w[0].score >= w[1].score));
        let mut keys: Vec<_> = many
            .candidates
            .iter()
            .map(|c| {
                let mut parts: Vec<Vec<u32>> = c
                    .symbols
                    .iter()
                    .map(|s| s.ink.iter().map(|r| r.stroke).collect())
                    .collect();
                parts.sort();
                (c.latex.clone(), parts)
            })
            .collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), many.candidates.len());
        for c in &many.candidates {
            assert_eq!(candidate_graph(c).canonical_latex().unwrap(), c.latex);
        }

        // A structure penalty of 0 puts readings without violations first.
        let clean = |c: &MathCandidate| crate::math_structure::violations(&candidate_graph(c)) == 0;
        let ranked = recognize_n_ranked(&model, &ink, &[3, 1, 2], &id, 5, None, Some(0.)).unwrap();
        ranked.validate_for(&region).unwrap();
        let flags: Vec<bool> = ranked.candidates.iter().map(clean).collect();
        assert!(flags.windows(2).all(|w| w[0] >= w[1]), "{flags:?}");
        // Without a penalty the ranking is that of recognize_n.
        let same = recognize_n_ranked(&model, &ink, &[3, 1, 2], &id, 5, None, None).unwrap();
        assert_eq!(same, many);
        // A syntax penalty of 0 puts syntactically valid readings first.
        let valid =
            |c: &MathCandidate| crate::math_structure::syntax_violations(&candidate_graph(c)) == 0;
        let checked =
            recognize_n_checked(&model, &ink, &[3, 1, 2], &id, 5, None, None, Some(0.)).unwrap();
        checked.validate_for(&region).unwrap();
        let flags: Vec<bool> = checked.candidates.iter().map(valid).collect();
        assert!(flags.windows(2).all(|w| w[0] >= w[1]), "{flags:?}");
    }

    #[test]
    fn constraints_follow_the_vocabulary() {
        let none = [false; 6];
        let x = Symbol::from_latex("x").unwrap();
        let sum = Symbol::from_latex("\\sum").unwrap();
        let bar = Symbol::from_latex("-").unwrap();
        let root = Symbol::from_latex("\\sqrt").unwrap();
        assert!(allowed(x, Relation::Sup, &none));
        assert!(!allowed(x, Relation::Above, &none));
        assert!(!allowed(x, Relation::Inside, &none));
        assert!(allowed(sum, Relation::Above, &none));
        assert!(allowed(root, Relation::Inside, &none));
        assert!(!allowed(root, Relation::Below, &none));
        let mut sup = none;
        sup[slot(Relation::Sup)] = true;
        assert!(!allowed(sum, Relation::Above, &sup));
        assert!(!allowed(bar, Relation::Above, &sup));
        assert!(!allowed(x, Relation::Sup, &sup));
        // v2 decorations: the group on one side, scripts, nothing inside.
        let arrow = Symbol::from_latex("\\overrightarrow").unwrap();
        let under = Symbol::from_latex("\\underline").unwrap();
        let iint = Symbol::from_latex("\\iint").unwrap();
        assert!(allowed(arrow, Relation::Below, &none));
        assert!(!allowed(arrow, Relation::Above, &none));
        assert!(!allowed(arrow, Relation::Inside, &none));
        assert!(allowed(arrow, Relation::Sub, &none));
        assert!(allowed(under, Relation::Above, &none));
        assert!(!allowed(under, Relation::Below, &none));
        assert!(allowed(iint, Relation::Below, &none));
        assert!(takes_group(arrow.index()) && takes_group(root.index()));
        assert!(!takes_group(x.index()));
    }
}
