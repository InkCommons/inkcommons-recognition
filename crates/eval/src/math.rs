//! Metrics for maths label graphs over strokes, from the published LgEval
//! and CROHME definitions (see `docs/evaluation.md`).
//!
//! A label graph over `n` primitives (strokes) has `n` node labels and
//! `n (n - 1)` directed edge labels. A node is labelled with the class of
//! its symbol. An edge is `*` (merge) between strokes of one symbol, the
//! relation name from every stroke of a parent symbol to every stroke of its
//! child, and `_` (no relation) otherwise. Strokes in only one graph are
//! absent (`?`) in the other, with `?` edges from them and `_` edges to them.

use core::fmt;
use std::collections::{BTreeMap, BTreeSet};

use inkcommons_math::{LabelGraph, Relation, Symbol};

/// Why a graph cannot be scored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MathScoreError {
    /// A symbol owns no stroke: label graphs are defined over strokes.
    NoStrokes {
        symbol: usize,
    },
    SharedStroke {
        stroke: u32,
    },
    EdgeOutOfRange {
        edge: usize,
    },
    /// Two relations join the same parent and child.
    DuplicateRelation {
        parent: usize,
        child: usize,
    },
    /// A graph compared by layout is not a valid label graph.
    InvalidLayout(String),
}

impl fmt::Display for MathScoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoStrokes { symbol } => write!(f, "symbol {symbol} owns no stroke"),
            Self::SharedStroke { stroke } => write!(f, "stroke {stroke} belongs to two symbols"),
            Self::EdgeOutOfRange { edge } => write!(f, "relation {edge} names an unknown symbol"),
            Self::DuplicateRelation { parent, child } => {
                write!(f, "two relations from symbol {parent} to symbol {child}")
            }
            Self::InvalidLayout(e) => write!(f, "invalid label graph: {e}"),
        }
    }
}

impl std::error::Error for MathScoreError {}

/// Hamming distances between two primitive label graphs (DRR 2013, §3.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Primitives {
    /// Strokes in either graph.
    pub n: usize,
    /// ΔC: node (stroke) labels that differ.
    pub classes: usize,
    /// ΔS: directed edges that differ where one graph says merge.
    pub segmentation: usize,
    /// ΔR: other directed edges that differ.
    pub relations: usize,
}

impl Primitives {
    /// ΔL = ΔS + ΔR, every differing edge label.
    pub fn edges(&self) -> usize {
        self.segmentation + self.relations
    }

    /// ΔB = ΔC + ΔL, the Hamming distance between the adjacency matrices.
    pub fn total(&self) -> usize {
        self.classes + self.edges()
    }

    /// ΔBn = ΔB / n², the share of the n² labels that differ.
    pub fn total_rate(&self) -> f64 {
        if self.n == 0 {
            return 0.;
        }
        self.total() as f64 / (self.n * self.n) as f64
    }

    /// ΔE, errors averaged over classification, segmentation and all
    /// relationships: (ΔC / n + √(ΔS / (n (n - 1))) + √(ΔL / (n (n - 1)))) / 3,
    /// or ΔC / n for a single stroke.
    pub fn weighted_rate(&self) -> f64 {
        match self.n {
            0 => 0.,
            1 => self.classes as f64,
            n => {
                let pairs = (n * (n - 1)) as f64;
                (self.classes as f64 / n as f64
                    + (self.segmentation as f64 / pairs).sqrt()
                    + (self.edges() as f64 / pairs).sqrt())
                    / 3.
            }
        }
    }
}

/// Object (symbol) and relation matches between a reference and a
/// hypothesis. A symbol is found when the hypothesis has a symbol with the
/// same strokes. A relation is found when both of its symbols are found and
/// the hypothesis joins them in the same direction (CROHME 2014, §V).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Objects {
    pub reference_symbols: usize,
    pub hypothesis_symbols: usize,
    /// Symbols with the same strokes.
    pub segments: usize,
    /// Symbols with the same strokes and label.
    pub segments_and_classes: usize,
    pub reference_relations: usize,
    pub hypothesis_relations: usize,
    /// Relations between found symbols, any label.
    pub relations: usize,
    /// Relations between found symbols with the same label.
    pub relations_and_classes: usize,
}

impl Objects {
    fn add(&mut self, other: &Objects) {
        self.reference_symbols += other.reference_symbols;
        self.hypothesis_symbols += other.hypothesis_symbols;
        self.segments += other.segments;
        self.segments_and_classes += other.segments_and_classes;
        self.reference_relations += other.reference_relations;
        self.hypothesis_relations += other.hypothesis_relations;
        self.relations += other.relations;
        self.relations_and_classes += other.relations_and_classes;
    }

    /// Strokes grouped and related as in the reference, labels aside: the
    /// structure of the expression is right.
    pub fn structure(&self) -> bool {
        self.segments == self.reference_symbols
            && self.segments == self.hypothesis_symbols
            && self.relations == self.reference_relations
            && self.relations == self.hypothesis_relations
    }

    /// Symbol and relation labels to change to reach the reference, when the
    /// structure is right. CROHME counts an expression with at most `k` such
    /// errors as correct "within `k` errors".
    pub fn label_errors(&self) -> Option<usize> {
        self.structure().then(|| {
            self.reference_symbols - self.segments_and_classes + self.reference_relations
                - self.relations_and_classes
        })
    }
}

/// The comparison of one expression.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Comparison {
    pub primitives: Primitives,
    pub objects: Objects,
}

/// Node and edge labels of a stroke graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Label {
    Absent,
    None,
    Merge,
    Symbol(Symbol),
    Relation(Relation),
}

/// A graph indexed by stroke.
struct Strokes {
    /// Symbol of each stroke.
    owner: BTreeMap<u32, usize>,
    symbols: Vec<Symbol>,
    /// Relation from parent to child symbol.
    relations: BTreeMap<(usize, usize), Relation>,
    /// Stroke set of each symbol.
    sets: Vec<BTreeSet<u32>>,
}

impl Strokes {
    fn new(graph: &LabelGraph) -> Result<Strokes, MathScoreError> {
        let mut owner = BTreeMap::new();
        let mut sets = Vec::new();
        for (i, symbol) in graph.symbols.iter().enumerate() {
            if symbol.strokes.is_empty() {
                return Err(MathScoreError::NoStrokes { symbol: i });
            }
            for &stroke in &symbol.strokes {
                if owner.insert(stroke, i).is_some_and(|j| j != i) {
                    return Err(MathScoreError::SharedStroke { stroke });
                }
            }
            sets.push(symbol.strokes.iter().copied().collect());
        }
        let mut relations = BTreeMap::new();
        for (k, e) in graph.edges.iter().enumerate() {
            let n = graph.symbols.len();
            if e.parent >= n || e.child >= n {
                return Err(MathScoreError::EdgeOutOfRange { edge: k });
            }
            if relations.insert((e.parent, e.child), e.relation).is_some() {
                return Err(MathScoreError::DuplicateRelation {
                    parent: e.parent,
                    child: e.child,
                });
            }
        }
        Ok(Strokes {
            owner,
            symbols: graph.symbols.iter().map(|s| s.symbol).collect(),
            relations,
            sets,
        })
    }

    fn node(&self, stroke: u32) -> Label {
        match self.owner.get(&stroke) {
            Some(&s) => Label::Symbol(self.symbols[s]),
            None => Label::Absent,
        }
    }

    fn edge(&self, from: u32, to: u32) -> Label {
        match (self.owner.get(&from), self.owner.get(&to)) {
            (None, _) => Label::Absent,
            (Some(_), None) => Label::None,
            (Some(a), Some(b)) if a == b => Label::Merge,
            (Some(a), Some(b)) => match self.relations.get(&(*a, *b)) {
                Some(&r) => Label::Relation(r),
                None => Label::None,
            },
        }
    }

    /// Symbols by stroke set, and relations by stroke sets.
    fn objects(&self) -> ObjectIndex<'_> {
        let symbols = self
            .sets
            .iter()
            .zip(&self.symbols)
            .map(|(set, &s)| (set, s))
            .collect();
        let relations = self
            .relations
            .iter()
            .map(|(&(p, c), &r)| ((&self.sets[p], &self.sets[c]), r))
            .collect();
        ObjectIndex { symbols, relations }
    }
}

struct ObjectIndex<'a> {
    symbols: BTreeMap<&'a BTreeSet<u32>, Symbol>,
    relations: BTreeMap<(&'a BTreeSet<u32>, &'a BTreeSet<u32>), Relation>,
}

/// Compare a hypothesis with a reference. Both graphs must give every
/// symbol its own strokes.
pub fn compare(
    reference: &LabelGraph,
    hypothesis: &LabelGraph,
) -> Result<Comparison, MathScoreError> {
    let r = Strokes::new(reference)?;
    let h = Strokes::new(hypothesis)?;
    let strokes: Vec<u32> = r
        .owner
        .keys()
        .chain(h.owner.keys())
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut p = Primitives {
        n: strokes.len(),
        ..Primitives::default()
    };
    for &a in &strokes {
        p.classes += usize::from(r.node(a) != h.node(a));
        for &b in &strokes {
            if a == b {
                continue;
            }
            let (x, y) = (r.edge(a, b), h.edge(a, b));
            if x == y {
                continue;
            }
            if x == Label::Merge || y == Label::Merge {
                p.segmentation += 1;
            } else {
                p.relations += 1;
            }
        }
    }
    let (ri, hi) = (r.objects(), h.objects());
    let mut o = Objects {
        reference_symbols: ri.symbols.len(),
        hypothesis_symbols: hi.symbols.len(),
        reference_relations: ri.relations.len(),
        hypothesis_relations: hi.relations.len(),
        ..Objects::default()
    };
    for (set, label) in &ri.symbols {
        if let Some(other) = hi.symbols.get(set) {
            o.segments += 1;
            o.segments_and_classes += usize::from(other == label);
        }
    }
    for (pair, relation) in &ri.relations {
        if let Some(other) = hi.relations.get(pair) {
            o.relations += 1;
            o.relations_and_classes += usize::from(other == relation);
        }
    }
    Ok(Comparison {
        primitives: p,
        objects: o,
    })
}

/// Compare by layout only, ignoring strokes: the symbol-level label graphs
/// (symLG) of CROHME 2019. Both graphs are normalised, then each symbol is
/// identified by its path from the root, the relation names from the root
/// to the symbol. Symbols with the same path are matched, and [`compare`]
/// runs on graphs where each path is one primitive. Segmentation is not
/// measured, so ΔS is 0. A layout-only reference, such as a written prompt
/// with no stroke assignment, can be compared with any hypothesis.
pub fn compare_layout(
    reference: &LabelGraph,
    hypothesis: &LabelGraph,
) -> Result<Comparison, MathScoreError> {
    let mut paths = BTreeMap::new();
    let r = by_path(reference, &mut paths)?;
    let h = by_path(hypothesis, &mut paths)?;
    compare(&r, &h)
}

/// The graph with each symbol owning one primitive: the number of its path.
fn by_path(
    graph: &LabelGraph,
    paths: &mut BTreeMap<String, u32>,
) -> Result<LabelGraph, MathScoreError> {
    if graph.symbols.is_empty() {
        return Ok(LabelGraph::default());
    }
    let mut graph = graph
        .normalized()
        .map_err(|e| MathScoreError::InvalidLayout(e.to_string()))?;
    let mut parent = vec![None; graph.symbols.len()];
    for e in &graph.edges {
        parent[e.child] = Some((e.parent, e.relation));
    }
    // A valid graph is a tree, so walking up always ends at the root.
    let names: Vec<String> = (0..parent.len())
        .map(|mut s| {
            let mut steps = Vec::new();
            while let Some((up, relation)) = parent[s] {
                steps.push(relation.name());
                s = up;
            }
            steps.push("O");
            steps.reverse();
            steps.join("/")
        })
        .collect();
    for (symbol, name) in graph.symbols.iter_mut().zip(names) {
        let next = paths.len() as u32;
        symbol.strokes = vec![*paths.entry(name).or_insert(next)];
    }
    Ok(graph)
}

/// Totals over a test set.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub expressions: usize,
    /// Expressions with no hypothesis, scored against an empty graph.
    pub missing: usize,
    /// Expressions with 0, at most 1 and at most 2 label errors.
    pub within: [usize; 3],
    pub structure: usize,
    pub primitives: Primitives,
    /// Sums of ΔBn and ΔE over expressions, for their means.
    pub total_rate_sum: f64,
    pub weighted_rate_sum: f64,
    pub objects: Objects,
}

impl Summary {
    pub fn add(&mut self, c: &Comparison, missing: bool) {
        self.expressions += 1;
        self.missing += usize::from(missing);
        if let Some(errors) = c.objects.label_errors() {
            for (k, count) in self.within.iter_mut().enumerate() {
                *count += usize::from(errors <= k);
            }
        }
        self.structure += usize::from(c.objects.structure());
        let (a, b) = (&mut self.primitives, &c.primitives);
        a.n += b.n;
        a.classes += b.classes;
        a.segmentation += b.segmentation;
        a.relations += b.relations;
        self.total_rate_sum += b.total_rate();
        self.weighted_rate_sum += b.weighted_rate();
        self.objects.add(&c.objects);
    }

    /// Share of expressions, 0 for an empty set.
    pub fn rate(&self, count: usize) -> f64 {
        ratio(count, self.expressions)
    }
}

/// `part / whole`, 0 when `whole` is 0.
pub fn ratio(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        0.
    } else {
        part as f64 / whole as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkcommons_math::lg;

    fn graph(text: &str) -> LabelGraph {
        lg::read(text).unwrap()
    }

    /// "2 + 2" in four strokes, the example of DRR 2013, figure 1, with
    /// layout tree relations only.
    const TWO_PLUS_TWO: &str = "O, a, 2, 1.0, 1\nO, b, +, 1.0, 2, 3\nO, c, 2, 1.0, 4\n\
        R, a, b, Right, 1.0\nR, b, c, Right, 1.0\n";

    #[test]
    fn identical_graphs_have_no_error() {
        let c = compare(&graph(TWO_PLUS_TWO), &graph(TWO_PLUS_TWO)).unwrap();
        assert_eq!(c.primitives.total(), 0);
        assert_eq!(c.primitives.n, 4);
        assert_eq!(c.objects.label_errors(), Some(0));
        assert_eq!(c.objects.segments, 3);
        assert_eq!(c.objects.relations_and_classes, 2);
    }

    #[test]
    fn a_missing_stroke_is_absent() {
        // "2 +" only. Stroke 4: node 2 vs ?, 1. Edges from 4: _ vs ?, 3.
        // Edges to 4: 2 -> 4 and 3 -> 4 Right vs _, 2; 1 -> 4 is _ in both.
        let hypothesis = graph("O, a, 2, 1.0, 1\nO, b, +, 1.0, 2, 3\nR, a, b, Right, 1.0\n");
        let c = compare(&graph(TWO_PLUS_TWO), &hypothesis).unwrap();
        assert_eq!(
            c.primitives,
            Primitives {
                n: 4,
                classes: 1,
                segmentation: 0,
                relations: 5
            }
        );
        assert_eq!(c.objects.segments, 2);
        assert_eq!(c.objects.relations, 1);
        assert_eq!(c.objects.label_errors(), None);
    }

    #[test]
    fn a_split_symbol_counts_segmentation_both_ways() {
        // "2 - 1 ^ 2": the + split into - (stroke 3) and 1 (stroke 2).
        // Nodes 2 and 3 differ: ΔC = 2. Edges 2 <-> 3: * vs _ and * vs Right
        // (- then 1): ΔS = 2. Edges 1 -> 2: Right vs _, 2 -> 4: Right vs Sup,
        // 3 -> 4: Right vs _: ΔR = 3, and 1 -> 3 stays Right.
        let hypothesis = graph(
            "O, a, 2, 1.0, 1\nO, m, -, 1.0, 3\nO, o, 1, 1.0, 2\nO, c, 2, 1.0, 4\n\
             R, a, m, Right, 1.0\nR, m, o, Right, 1.0\nR, o, c, Sup, 1.0\n",
        );
        let c = compare(&graph(TWO_PLUS_TWO), &hypothesis).unwrap();
        let p = c.primitives;
        assert_eq!((p.classes, p.segmentation, p.relations), (2, 2, 3));
        assert_eq!((p.edges(), p.total()), (5, 7));
        assert!((p.total_rate() - 7. / 16.).abs() < 1e-12);
        let e = (2. / 4. + (2f64 / 12.).sqrt() + (5f64 / 12.).sqrt()) / 3.;
        assert!((p.weighted_rate() - e).abs() < 1e-12);
        // Only the two 2s keep their strokes, and no relation joins them.
        assert_eq!((c.objects.segments, c.objects.segments_and_classes), (2, 2));
        assert_eq!(c.objects.relations, 0);
        assert!(!c.objects.structure());
    }

    #[test]
    fn label_errors_need_the_right_structure() {
        // "2 + 7" with "2 + _1": one symbol and one relation label wrong.
        let reference = graph(
            "O, a, 2, 1.0, 1\nO, b, +, 1.0, 2, 3\nO, c, 7, 1.0, 4\n\
             R, a, b, Right, 1.0\nR, b, c, Right, 1.0\n",
        );
        let hypothesis = graph(
            "O, a, 2, 1.0, 1\nO, b, +, 1.0, 2, 3\nO, c, 1, 1.0, 4\n\
             R, a, b, Right, 1.0\nR, b, c, Sub, 1.0\n",
        );
        let c = compare(&reference, &hypothesis).unwrap();
        assert!(c.objects.structure());
        assert_eq!(c.objects.label_errors(), Some(2));
        // Stroke 4: 1 node label; edges 2 -> 4 and 3 -> 4: Right vs Sub.
        assert_eq!(c.primitives.total(), 3);
        let mut summary = Summary::default();
        summary.add(&c, false);
        assert_eq!(summary.within, [0, 0, 1]);
        assert_eq!(summary.structure, 1);
    }

    #[test]
    fn an_empty_hypothesis_misses_everything() {
        let c = compare(&graph(TWO_PLUS_TWO), &graph("")).unwrap();
        // 4 absent nodes, and all 12 edges are absent: 2 of them were merges.
        assert_eq!(
            c.primitives,
            Primitives {
                n: 4,
                classes: 4,
                segmentation: 2,
                relations: 10
            }
        );
        assert_eq!(c.objects.hypothesis_symbols, 0);
        assert_eq!(c.objects.label_errors(), None);
    }

    #[test]
    fn a_single_stroke_uses_the_class_rate() {
        let c = compare(&graph("O, a, x, 1.0, 0\n"), &graph("O, a, y, 1.0, 0\n")).unwrap();
        assert_eq!(c.primitives.weighted_rate(), 1.);
        assert_eq!(c.primitives.total_rate(), 1.);
    }

    #[test]
    fn layout_comparison_ignores_strokes() {
        let reference = LabelGraph::from_latex("x ^ { 2 } + 1").unwrap();
        // The same layout over any strokes, even split differently.
        let hypothesis = graph(
            "O, a, x, 1.0, 0, 1\nO, b, 2, 1.0, 2\nO, c, +, 1.0, 3, 4\nO, d, 1, 1.0, 5\n\
             R, a, b, Sup, 1.0\nR, a, c, Right, 1.0\nR, c, d, Right, 1.0\n",
        );
        let c = compare_layout(&reference, &hypothesis).unwrap();
        assert_eq!(c.primitives.total(), 0);
        assert_eq!(c.primitives.n, 4);
        assert_eq!(c.objects.label_errors(), Some(0));
        // Limits written at the corners normalise to the same layout.
        let corners = graph(
            "O, s, \\sum, 1.0, 0\nO, i, i, 1.0, 1\nO, n, n, 1.0, 2\n\
             R, s, i, Sub, 1.0\nR, s, n, Sup, 1.0\n",
        );
        let limits = LabelGraph::from_latex(r"\sum _ { i } ^ { n }").unwrap();
        assert_eq!(
            compare_layout(&limits, &corners)
                .unwrap()
                .objects
                .label_errors(),
            Some(0)
        );
    }

    #[test]
    fn layout_errors_count_by_position_in_the_tree() {
        let reference = LabelGraph::from_latex("x ^ { 2 } + 1").unwrap();
        // A wrong label keeps the structure: one error.
        let y = LabelGraph::from_latex("y ^ { 2 } + 1").unwrap();
        let c = compare_layout(&reference, &y).unwrap();
        assert!(c.objects.structure());
        assert_eq!(c.objects.label_errors(), Some(1));
        assert_eq!((c.primitives.classes, c.primitives.segmentation), (1, 0));
        // "x 2 + 1" on one baseline: the 2 moves from O/Sup to O/Right, and
        // + and 1 move one step right. Three paths are shared, but only x
        // keeps its label there.
        let flat = LabelGraph::from_latex("x 2 + 1").unwrap();
        let c = compare_layout(&reference, &flat).unwrap();
        assert!(!c.objects.structure());
        assert_eq!(c.objects.label_errors(), None);
        assert_eq!((c.objects.segments, c.objects.reference_symbols), (3, 4));
        assert_eq!(c.objects.segments_and_classes, 1);
        // Paths: reference O, O/Sup, O/Right, O/Right/Right; hypothesis O,
        // O/Right, O/Right/Right, O/Right/Right/Right. Nodes: O/Sup and
        // O/Right/Right/Right are absent in one graph (2), O/Right and
        // O/Right/Right change label (2).
        assert_eq!(c.primitives.classes, 4);
        let mut summary = Summary::default();
        summary.add(&compare_layout(&reference, &reference).unwrap(), false);
        summary.add(&c, false);
        assert_eq!(summary.within, [1, 1, 1]);
        // An invalid graph is reported, not scored.
        let forest = graph("O, a, x, 1.0\nO, b, y, 1.0\n");
        assert!(matches!(
            compare_layout(&reference, &forest),
            Err(MathScoreError::InvalidLayout(_))
        ));
    }

    #[test]
    fn graphs_must_own_their_strokes() {
        let shared = graph("O, a, x, 1.0, 0\nO, b, y, 1.0, 0\n");
        assert_eq!(
            compare(&shared, &shared),
            Err(MathScoreError::SharedStroke { stroke: 0 })
        );
        let layout = LabelGraph::from_latex("x").unwrap();
        assert_eq!(
            compare(&layout, &layout),
            Err(MathScoreError::NoStrokes { symbol: 0 })
        );
    }
}
