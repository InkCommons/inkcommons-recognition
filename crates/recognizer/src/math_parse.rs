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
//! The candidate score is the geometric mean of the probabilities of the
//! kept symbol labels and relations.

use crate::math::{
    MathAlternative, MathCandidate, MathRecognition, MathRelation, MathSymbol, MATH_RESULT_VERSION,
    MATH_VOCABULARY,
};
use crate::stroke_graph::pair_labels;
use crate::symbol::SYMBOL_MAX_STROKES;
use crate::symbol_mlp::{StrokeModel, StrokeModelError};
use crate::{Ink, InkRange, Model};
use inkcommons_math::{Edge, GraphError, GraphSymbol, LabelGraph, Relation, Symbol};
use std::collections::BTreeMap;

/// Alternatives kept per symbol.
pub const ALTERNATIVES: usize = 3;
/// Groups to the right paired with each group at symbol level.
pub const RIGHT_NEIGHBOURS: usize = 2;
/// Merge probability above which two strokes form one symbol.
pub const MERGE_THRESHOLD: f32 = 0.5;

/// A symbol hypothesis: region strokes, in writing order, and class
/// probabilities in vocabulary order.
#[derive(Clone, Debug)]
struct Group {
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
    let limits = matches!(latex, "\\sum" | "\\prod" | "\\lim" | "\\int");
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
fn layout(groups: &mut [Group], scores: &Scores) -> (LabelGraph, bool) {
    let mut banned = Vec::new();
    for _ in 0..(2 * groups.len() + 4) {
        let g = graph(groups, tree(groups, scores, &banned));
        match g.validate().and_then(|_| g.to_tree().map(|_| ())) {
            Ok(()) => return (g, false),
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
            Err(GraphError::MissingRadicand { symbol }) => {
                let group = &mut groups[symbol];
                let current = group.label;
                group.label = ranked(&group.probabilities)
                    .into_iter()
                    .find(|&k| k != current && Symbol::from_index(k).unwrap().latex() != "\\sqrt")
                    .expect("more than one class");
            }
            Err(_) => break,
        }
    }
    // One row, left to right. Roots become their best other label.
    for group in groups.iter_mut() {
        if Symbol::from_index(group.label).unwrap().latex() == "\\sqrt" {
            group.label = ranked(&group.probabilities)
                .into_iter()
                .find(|&k| Symbol::from_index(k).unwrap().latex() != "\\sqrt")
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

/// The groups of one region and the relation scores between them.
fn analyse(
    model: &StrokeModel,
    ink: &Ink,
    strokes: &[u32],
) -> Result<(Vec<Group>, Scores), StrokeModelError> {
    let (scale, pairs) = model.score_pairs(ink, strokes)?;
    let n = strokes.len();
    let mut parent: Vec<usize> = (0..n).collect();
    for pair in &pairs {
        if pair.probabilities[1] > MERGE_THRESHOLD {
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
    let parts: Vec<Vec<u32>> = members
        .into_values()
        .flat_map(|m| {
            if m.len() > SYMBOL_MAX_STROKES {
                m.into_iter().map(|s| vec![s]).collect()
            } else {
                vec![m]
            }
        })
        .collect();
    let mut owner = vec![0; n];
    let mut groups = Vec::with_capacity(parts.len());
    for (k, part) in parts.into_iter().enumerate() {
        for &s in &part {
            owner[s as usize] = k;
        }
        let probabilities = model.score_symbol(ink, strokes, &part, scale)?;
        let bounds = part
            .iter()
            .flat_map(|&s| &ink.strokes[strokes[s as usize] as usize].points)
            .fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| {
                (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y))
            });
        groups.push(Group {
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
    for pair in &pairs {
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

/// Recognise one maths region: the strokes of `ink` listed in `strokes`, in
/// writing order. The result uses region stroke indices.
pub fn recognize(
    model: &StrokeModel,
    ink: &Ink,
    strokes: &[u32],
    id: &Model,
) -> Result<MathRecognition, StrokeModelError> {
    let (mut groups, scores) = analyse(model, ink, strokes)?;
    let (layout, flat) = layout(&mut groups, &scores);
    let canonical = layout
        .normalized()
        .map_err(|_| StrokeModelError::Model("no valid layout"))?;
    // Scores of the kept decisions.
    let mut logs = Vec::new();
    for g in &groups {
        logs.push(g.probabilities[g.label].max(1e-9).ln());
    }
    if !flat {
        for e in &layout.edges {
            let s = scores
                .get(&(e.parent, e.child))
                .map_or(0., |s| s[slot(e.relation)]);
            logs.push(s.max(1e-9).ln());
        }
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
                        end: ink.strokes[strokes[r as usize] as usize].points.len() as u32,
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
        latex: canonical
            .canonical_latex()
            .map_err(|_| StrokeModelError::Model("no valid layout"))?,
        mathml: canonical
            .mathml()
            .map_err(|_| StrokeModelError::Model("no valid layout"))?,
        unassigned: Vec::new(),
    };
    Ok(MathRecognition {
        version: MATH_RESULT_VERSION,
        vocabulary: MATH_VOCABULARY.to_string(),
        partial: false,
        model: id.clone(),
        candidates: vec![candidate],
    })
}

/// The label graph of the best candidate, with region stroke indices.
pub fn best_graph(result: &MathRecognition) -> Option<LabelGraph> {
    let best = result.best()?;
    Some(LabelGraph {
        symbols: best
            .symbols
            .iter()
            .map(|s| GraphSymbol {
                symbol: Symbol::from_latex(&s.label).expect("vocabulary label"),
                strokes: s.ink.iter().map(|r| r.stroke).collect(),
                source: None,
            })
            .collect(),
        edges: best
            .relations
            .iter()
            .map(|r| Edge {
                parent: r.parent as usize,
                child: r.child as usize,
                relation: r.relation,
            })
            .collect(),
    })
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
        let (g, flat) = layout(&mut groups, &s);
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
        let (g, flat) = layout(&mut groups, &s);
        assert!(!flat);
        assert_eq!(g.canonical_latex().unwrap(), "- y");
    }

    #[test]
    fn a_root_without_radicand_takes_another_label() {
        let mut groups = vec![group("\\sqrt", &[0], 0.), group("2", &[1], 1.)];
        let s = scores(&[((0, 1), Relation::Right, 0.9)]);
        let (g, _) = layout(&mut groups, &s);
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
        let (g, flat) = layout(&mut groups, &s);
        assert!(!flat);
        assert_eq!(g.canonical_latex().unwrap(), "a ^ { 2 } b");
    }

    /// Zero weights give uniform scores: no merge, the first class for
    /// every stroke and no preferred relation. The result is still a valid
    /// maths result over the input strokes.
    #[test]
    fn uniform_models_still_give_a_valid_reading() {
        use crate::stroke_graph::{CONTEXT_FEATURES, PAIR_FEATURES};
        use crate::symbol_mlp::tests::export_with;
        use crate::symbol_mlp::{SymbolMlp, SYMBOL_MLP_ARCHITECTURE};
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
        let classes = Symbol::all().count();
        let pair_text: String = labels.iter().map(|l| format!("{l}\n")).collect();
        let symbol_text: String = Symbol::all().map(|s| format!("{}\n", s.latex())).collect();
        let model = StrokeModel::new(
            SymbolMlp::from_bytes(
                &zero(labels.len(), PAIR_FEATURES, "pairs"),
                pair_text.as_bytes(),
            )
            .unwrap(),
            SymbolMlp::from_bytes(
                &zero(classes, CONTEXT_FEATURES, "context"),
                symbol_text.as_bytes(),
            )
            .unwrap(),
        )
        .unwrap();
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
    }
}
