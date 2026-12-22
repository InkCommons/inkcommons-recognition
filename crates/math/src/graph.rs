//! Symbol label graphs: symbols with their strokes and the relations between
//! them.

use core::fmt;
use core::ops::Range;
use std::collections::BTreeMap;

use crate::tree::{Node, Row, Scripts};
use crate::vocabulary::{ScriptPlacement, Symbol};
use crate::{latex, mathml};

/// Spatial relation from a parent symbol to a child symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Relation {
    Right,
    Sup,
    Sub,
    Above,
    Below,
    Inside,
}

impl Relation {
    pub const ALL: [Relation; 6] = [
        Relation::Right,
        Relation::Sup,
        Relation::Sub,
        Relation::Above,
        Relation::Below,
        Relation::Inside,
    ];

    /// Name used in `.lg` files and reports.
    pub fn name(self) -> &'static str {
        match self {
            Relation::Right => "Right",
            Relation::Sup => "Sup",
            Relation::Sub => "Sub",
            Relation::Above => "Above",
            Relation::Below => "Below",
            Relation::Inside => "Inside",
        }
    }

    pub fn from_name(name: &str) -> Option<Relation> {
        Relation::ALL.into_iter().find(|r| r.name() == name)
    }

    fn slot(self) -> usize {
        self as usize
    }
}

impl fmt::Display for Relation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A symbol in a label graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphSymbol {
    pub symbol: Symbol,
    /// Stroke ordinals of the ink, in any order. Empty in a layout-only graph.
    pub strokes: Vec<u32>,
    /// Byte range of the LaTeX token that produced the symbol, if any.
    pub source: Option<Range<usize>>,
}

/// A directed relation between two symbols, by index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Edge {
    pub parent: usize,
    pub child: usize,
    pub relation: Relation,
}

/// Why a label graph is not a valid layout. Indices refer to symbols.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GraphError {
    Empty,
    EdgeOutOfRange {
        edge: usize,
    },
    SelfLoop {
        symbol: usize,
    },
    SecondParent {
        symbol: usize,
    },
    DuplicateRelation {
        symbol: usize,
        relation: Relation,
    },
    NoRoot,
    SeveralRoots {
        first: usize,
        second: usize,
    },
    /// Some symbols cannot be reached from the root.
    Unreachable {
        symbol: usize,
    },
    InvalidRelation {
        symbol: usize,
        relation: Relation,
    },
    /// A fraction bar needs both a numerator and a denominator.
    IncompleteFraction {
        symbol: usize,
    },
    MissingRadicand {
        symbol: usize,
    },
    /// v2: a decoration needs the group it decorates (`Below`, or `Above`
    /// for `\underline`).
    MissingDecorated {
        symbol: usize,
    },
    /// `Sup` and `Above` (or `Sub` and `Below`) on the same symbol.
    ConflictingScripts {
        symbol: usize,
    },
    SharedStroke {
        stroke: u32,
    },
    /// Some symbols have strokes and others do not.
    MissingStrokes {
        symbol: usize,
    },
    TooDeep {
        symbol: usize,
    },
}

impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GraphError::Empty => write!(f, "empty graph"),
            GraphError::EdgeOutOfRange { edge } => {
                write!(f, "edge {edge} refers to a missing symbol")
            }
            GraphError::SelfLoop { symbol } => write!(f, "symbol {symbol} relates to itself"),
            GraphError::SecondParent { symbol } => write!(f, "symbol {symbol} has two parents"),
            GraphError::DuplicateRelation { symbol, relation } => {
                write!(f, "symbol {symbol} has two {relation} children")
            }
            GraphError::NoRoot => write!(f, "every symbol has a parent"),
            GraphError::SeveralRoots { first, second } => {
                write!(f, "symbols {first} and {second} both have no parent")
            }
            GraphError::Unreachable { symbol } => {
                write!(f, "symbol {symbol} is not reachable from the root")
            }
            GraphError::InvalidRelation { symbol, relation } => {
                write!(f, "symbol {symbol} cannot have a {relation} child")
            }
            GraphError::IncompleteFraction { symbol } => {
                write!(f, "fraction bar {symbol} needs Above and Below children")
            }
            GraphError::MissingRadicand { symbol } => {
                write!(f, "root {symbol} has no Inside child")
            }
            GraphError::MissingDecorated { symbol } => {
                write!(f, "decoration {symbol} has no decorated group")
            }
            GraphError::ConflictingScripts { symbol } => {
                write!(
                    f,
                    "symbol {symbol} has both corner and limit scripts on one side"
                )
            }
            GraphError::SharedStroke { stroke } => {
                write!(f, "stroke {stroke} belongs to two symbols")
            }
            GraphError::MissingStrokes { symbol } => write!(f, "symbol {symbol} has no strokes"),
            GraphError::TooDeep { symbol } => write!(f, "nesting too deep at symbol {symbol}"),
        }
    }
}

impl std::error::Error for GraphError {}

/// Symbols and relations of one formula. A valid graph is a tree over the
/// symbols that converts to a layout [`Row`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LabelGraph {
    pub symbols: Vec<GraphSymbol>,
    pub edges: Vec<Edge>,
}

impl LabelGraph {
    /// Graph of a layout tree. Symbols are numbered in reading order: each
    /// node, then its index, upper and lower parts, in the order of the
    /// canonical LaTeX. Strokes are empty.
    pub fn from_tree(row: &Row) -> LabelGraph {
        let mut graph = LabelGraph::default();
        graph.add_row(row);
        graph
    }

    /// Read LaTeX and build its layout-only graph, with source spans.
    pub fn from_latex(source: &str) -> Result<LabelGraph, latex::ParseError> {
        latex::parse(source).map(|row| LabelGraph::from_tree(&row))
    }

    fn push(&mut self, symbol: Symbol, source: Option<&Range<usize>>) -> usize {
        self.symbols.push(GraphSymbol {
            symbol,
            strokes: Vec::new(),
            source: source.cloned(),
        });
        self.symbols.len() - 1
    }

    fn link(&mut self, parent: usize, child: usize, relation: Relation) {
        self.edges.push(Edge {
            parent,
            child,
            relation,
        });
    }

    /// Add a row and return the index of its first symbol.
    fn add_row(&mut self, row: &Row) -> usize {
        let mut first = None;
        let mut previous: Option<usize> = None;
        for node in &row.0 {
            let head = self.add_node(node);
            if let Some(previous) = previous {
                self.link(previous, head, Relation::Right);
            }
            first.get_or_insert(head);
            previous = Some(head);
        }
        first.expect("rows are not empty")
    }

    fn add_scripts(&mut self, head: usize, scripts: &Scripts, placement: ScriptPlacement) {
        let (sub, sup) = match placement {
            ScriptPlacement::Corner => (Relation::Sub, Relation::Sup),
            ScriptPlacement::Limits => (Relation::Below, Relation::Above),
        };
        if let Some(row) = &scripts.sub {
            let child = self.add_row(row);
            self.link(head, child, sub);
        }
        if let Some(row) = &scripts.sup {
            let child = self.add_row(row);
            self.link(head, child, sup);
        }
    }

    fn add_node(&mut self, node: &Node) -> usize {
        match node {
            Node::Symbol {
                symbol,
                scripts,
                span,
            } => {
                let head = self.push(*symbol, span.as_ref());
                self.add_scripts(head, scripts, symbol.script_placement());
                head
            }
            Node::Fraction {
                numerator,
                denominator,
                span,
            } => {
                let bar = self.push(bar_symbol(), span.as_ref());
                let child = self.add_row(numerator);
                self.link(bar, child, Relation::Above);
                let child = self.add_row(denominator);
                self.link(bar, child, Relation::Below);
                bar
            }
            Node::Root {
                index,
                radicand,
                scripts,
                span,
            } => {
                let head = self.push(root_symbol(), span.as_ref());
                if let Some(index) = index {
                    let child = self.add_row(index);
                    self.link(head, child, Relation::Above);
                }
                let child = self.add_row(radicand);
                self.link(head, child, Relation::Inside);
                self.add_scripts(head, scripts, ScriptPlacement::Corner);
                head
            }
            Node::Decorated {
                decoration,
                body,
                scripts,
                span,
            } => {
                let head = self.push(*decoration, span.as_ref());
                let relation = decoration.decorated_by().expect("a decoration symbol");
                let child = self.add_row(body);
                self.link(head, child, relation);
                self.add_scripts(head, scripts, ScriptPlacement::Corner);
                head
            }
        }
    }

    /// Check the structure and strokes, and return the root symbol.
    pub fn validate(&self) -> Result<usize, GraphError> {
        self.check_strokes()?;
        let children = self.children()?;
        let root = self.root()?;
        let mut seen = vec![false; self.symbols.len()];
        self.node_rows(root, &children, 0, &mut |s| seen[s] = true)?;
        match seen.iter().position(|s| !s) {
            Some(symbol) => Err(GraphError::Unreachable { symbol }),
            None => Ok(root),
        }
    }

    /// Layout tree of a valid graph. `Above` and `Below` limits of `\int` and
    /// `\iint`, and
    /// `Sup` and `Sub` scripts of `\sum`, `\prod` and `\lim`, are accepted and
    /// map to the same tree as the canonical placement.
    pub fn to_tree(&self) -> Result<Row, GraphError> {
        let root = self.validate()?;
        let children = self.children()?;
        self.build_row(root, &children, 0)
    }

    /// Canonical LaTeX of a valid graph.
    pub fn canonical_latex(&self) -> Result<String, GraphError> {
        self.to_tree().map(|row| latex::canonical(&row))
    }

    /// Presentation MathML of a valid graph, as defined by maths result v1.
    pub fn mathml(&self) -> Result<String, GraphError> {
        self.to_tree().map(|row| mathml::write(&row))
    }

    /// Whether a valid graph is already canonical: symbols in reading order
    /// and canonical relations, so that it equals its [`normalized`] form up
    /// to edge order.
    ///
    /// [`normalized`]: LabelGraph::normalized
    pub fn is_canonical(&self) -> Result<bool, GraphError> {
        let normalized = self.normalized()?;
        let same_symbols = normalized
            .symbols
            .iter()
            .zip(&self.symbols)
            .all(|(a, b)| a.symbol == b.symbol);
        let mut edges = self.edges.clone();
        let mut expected = normalized.edges;
        edges.sort();
        expected.sort();
        Ok(same_symbols && edges == expected)
    }

    /// The same layout with canonical relations and symbol order, keeping
    /// each symbol's strokes.
    pub fn normalized(&self) -> Result<LabelGraph, GraphError> {
        let row = self.to_tree()?;
        let mut order = Vec::new();
        let children = self.children()?;
        self.reading_order(self.root()?, &children, &mut order);
        let mut graph = LabelGraph::from_tree(&row);
        for (target, source) in graph.symbols.iter_mut().zip(order) {
            target.strokes = self.symbols[source].strokes.clone();
            target.source = self.symbols[source].source.clone();
        }
        Ok(graph)
    }

    fn check_strokes(&self) -> Result<(), GraphError> {
        if self.symbols.is_empty() {
            return Err(GraphError::Empty);
        }
        let with_strokes = self
            .symbols
            .iter()
            .filter(|s| !s.strokes.is_empty())
            .count();
        if with_strokes != 0 && with_strokes != self.symbols.len() {
            let symbol = self
                .symbols
                .iter()
                .position(|s| s.strokes.is_empty())
                .unwrap_or(0);
            return Err(GraphError::MissingStrokes { symbol });
        }
        let mut owner = BTreeMap::new();
        for (index, symbol) in self.symbols.iter().enumerate() {
            for &stroke in &symbol.strokes {
                if let Some(previous) = owner.insert(stroke, index) {
                    if previous != index {
                        return Err(GraphError::SharedStroke { stroke });
                    }
                }
            }
        }
        Ok(())
    }

    /// Children of each symbol by relation slot.
    fn children(&self) -> Result<Vec<[Option<usize>; 6]>, GraphError> {
        let n = self.symbols.len();
        let mut children = vec![[None; 6]; n];
        let mut has_parent = vec![false; n];
        for (index, edge) in self.edges.iter().enumerate() {
            if edge.parent >= n || edge.child >= n {
                return Err(GraphError::EdgeOutOfRange { edge: index });
            }
            if edge.parent == edge.child {
                return Err(GraphError::SelfLoop { symbol: edge.child });
            }
            if std::mem::replace(&mut has_parent[edge.child], true) {
                return Err(GraphError::SecondParent { symbol: edge.child });
            }
            let slot = &mut children[edge.parent][edge.relation.slot()];
            if slot.replace(edge.child).is_some() {
                return Err(GraphError::DuplicateRelation {
                    symbol: edge.parent,
                    relation: edge.relation,
                });
            }
        }
        Ok(children)
    }

    fn root(&self) -> Result<usize, GraphError> {
        let mut has_parent = vec![false; self.symbols.len()];
        for edge in &self.edges {
            if let Some(flag) = has_parent.get_mut(edge.child) {
                *flag = true;
            }
        }
        let mut roots = has_parent
            .iter()
            .enumerate()
            .filter(|(_, p)| !**p)
            .map(|(i, _)| i);
        match (roots.next(), roots.next()) {
            (None, _) => Err(GraphError::NoRoot),
            (Some(first), Some(second)) => Err(GraphError::SeveralRoots { first, second }),
            (Some(root), None) => Ok(root),
        }
    }

    /// Visit every symbol reachable from `start` along rows, checking depth.
    fn node_rows(
        &self,
        start: usize,
        children: &[[Option<usize>; 6]],
        depth: usize,
        visit: &mut dyn FnMut(usize),
    ) -> Result<(), GraphError> {
        if depth > latex::MAX_DEPTH {
            return Err(GraphError::TooDeep { symbol: start });
        }
        let mut current = Some(start);
        let mut steps = 0;
        while let Some(symbol) = current {
            steps += 1;
            if steps > self.symbols.len() {
                return Err(GraphError::Unreachable { symbol });
            }
            visit(symbol);
            for relation in &Relation::ALL[1..] {
                if let Some(child) = children[symbol][relation.slot()] {
                    self.node_rows(child, children, depth + 1, visit)?;
                }
            }
            current = children[symbol][Relation::Right.slot()];
        }
        Ok(())
    }

    fn reading_order(&self, start: usize, children: &[[Option<usize>; 6]], out: &mut Vec<usize>) {
        let mut current = Some(start);
        while let Some(symbol) = current {
            out.push(symbol);
            let c = &children[symbol];
            let slot = |r: Relation| c[r.slot()];
            let symbol_kind = self.symbols[symbol].symbol;
            // Same order as `from_tree`.
            let parts: Vec<Option<usize>> = if symbol_kind == bar_symbol()
                && (slot(Relation::Above).is_some() || slot(Relation::Below).is_some())
            {
                vec![slot(Relation::Above), slot(Relation::Below)]
            } else if let Some(body) = symbol_kind.decorated_by() {
                vec![slot(body), slot(Relation::Sub), slot(Relation::Sup)]
            } else if symbol_kind == root_symbol() {
                vec![
                    slot(Relation::Above),
                    slot(Relation::Inside),
                    slot(Relation::Sub),
                    slot(Relation::Sup),
                ]
            } else {
                vec![
                    slot(Relation::Sub).or(slot(Relation::Below)),
                    slot(Relation::Sup).or(slot(Relation::Above)),
                ]
            };
            for child in parts.into_iter().flatten() {
                self.reading_order(child, children, out);
            }
            current = slot(Relation::Right);
        }
    }

    fn build_row(
        &self,
        start: usize,
        children: &[[Option<usize>; 6]],
        depth: usize,
    ) -> Result<Row, GraphError> {
        if depth > latex::MAX_DEPTH {
            return Err(GraphError::TooDeep { symbol: start });
        }
        let mut nodes = Vec::new();
        let mut current = Some(start);
        while let Some(symbol) = current {
            nodes.push(self.build_node(symbol, &children[symbol], children, depth)?);
            current = children[symbol][Relation::Right.slot()];
        }
        Ok(Row(nodes))
    }

    fn build_node(
        &self,
        symbol: usize,
        c: &[Option<usize>; 6],
        children: &[[Option<usize>; 6]],
        depth: usize,
    ) -> Result<Node, GraphError> {
        let row = |child: Option<usize>| -> Result<Option<Row>, GraphError> {
            child
                .map(|s| self.build_row(s, children, depth + 1))
                .transpose()
        };
        let slot = |r: Relation| c[r.slot()];
        let invalid = |relation: Relation| GraphError::InvalidRelation { symbol, relation };
        let kind = self.symbols[symbol].symbol;
        let span = self.symbols[symbol].source.clone();

        if kind == bar_symbol()
            && (slot(Relation::Above).is_some() || slot(Relation::Below).is_some())
        {
            let (Some(above), Some(below)) = (slot(Relation::Above), slot(Relation::Below)) else {
                return Err(GraphError::IncompleteFraction { symbol });
            };
            for relation in [Relation::Sup, Relation::Sub, Relation::Inside] {
                if slot(relation).is_some() {
                    return Err(invalid(relation));
                }
            }
            return Ok(Node::Fraction {
                numerator: self.build_row(above, children, depth + 1)?,
                denominator: self.build_row(below, children, depth + 1)?,
                span,
            });
        }

        if kind == root_symbol() {
            if slot(Relation::Below).is_some() {
                return Err(invalid(Relation::Below));
            }
            let radicand = slot(Relation::Inside).ok_or(GraphError::MissingRadicand { symbol })?;
            return Ok(Node::Root {
                index: row(slot(Relation::Above))?,
                radicand: self.build_row(radicand, children, depth + 1)?,
                scripts: Scripts {
                    sub: row(slot(Relation::Sub))?,
                    sup: row(slot(Relation::Sup))?,
                },
                span,
            });
        }

        if let Some(body) = kind.decorated_by() {
            for relation in [Relation::Above, Relation::Below, Relation::Inside] {
                if relation != body && slot(relation).is_some() {
                    return Err(invalid(relation));
                }
            }
            let body = slot(body).ok_or(GraphError::MissingDecorated { symbol })?;
            return Ok(Node::Decorated {
                decoration: kind,
                body: self.build_row(body, children, depth + 1)?,
                scripts: Scripts {
                    sub: row(slot(Relation::Sub))?,
                    sup: row(slot(Relation::Sup))?,
                },
                span,
            });
        }

        if slot(Relation::Inside).is_some() {
            return Err(invalid(Relation::Inside));
        }
        let takes_limits = kind.script_placement() == ScriptPlacement::Limits || kind.is_integral();
        if !takes_limits {
            for relation in [Relation::Above, Relation::Below] {
                if slot(relation).is_some() {
                    return Err(invalid(relation));
                }
            }
        }
        let side = |corner: Relation, limit: Relation| match (slot(corner), slot(limit)) {
            (Some(_), Some(_)) => Err(GraphError::ConflictingScripts { symbol }),
            (a, b) => Ok(a.or(b)),
        };
        let sub = side(Relation::Sub, Relation::Below)?;
        let sup = side(Relation::Sup, Relation::Above)?;
        Ok(Node::Symbol {
            symbol: kind,
            scripts: Scripts {
                sub: row(sub)?,
                sup: row(sup)?,
            },
            span,
        })
    }
}

fn bar_symbol() -> Symbol {
    Symbol::from_latex("-").expect("minus is in the vocabulary")
}

fn root_symbol() -> Symbol {
    Symbol::from_latex("\\sqrt").expect("sqrt is in the vocabulary")
}
