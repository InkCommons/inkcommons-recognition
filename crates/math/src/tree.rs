//! Layout trees: what a formula looks like, not what it means.

use core::ops::Range;

use crate::vocabulary::Symbol;

/// A horizontal sequence of nodes. Rows inside a formula are never empty.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Row(pub Vec<Node>);

/// Superscript and subscript rows of a node.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Scripts {
    pub sub: Option<Row>,
    pub sup: Option<Row>,
}

impl Scripts {
    pub fn is_empty(&self) -> bool {
        self.sub.is_none() && self.sup.is_none()
    }
}

/// One element of a row.
///
/// `span` is the byte range of the token in the LaTeX source that produced
/// the node, when the tree was read from LaTeX: the symbol itself, `\frac`
/// or `\sqrt`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Symbol {
        symbol: Symbol,
        scripts: Scripts,
        span: Option<Range<usize>>,
    },
    /// Drawn as a numerator, a bar (the `-` symbol) and a denominator.
    Fraction {
        numerator: Row,
        denominator: Row,
        span: Option<Range<usize>>,
    },
    /// A `\sqrt` symbol with an optional index.
    Root {
        index: Option<Row>,
        radicand: Row,
        scripts: Scripts,
        span: Option<Range<usize>>,
    },
    /// v2: a decoration symbol (`\overrightarrow`, `\overleftarrow`,
    /// `\overline`, `\underline`) over or under a group. Scripts attach to
    /// the decorated group: `\vec{e}_x`.
    Decorated {
        decoration: Symbol,
        body: Row,
        scripts: Scripts,
        span: Option<Range<usize>>,
    },
}

impl Node {
    /// Source span, if the node was read from LaTeX.
    pub fn span(&self) -> Option<&Range<usize>> {
        match self {
            Node::Symbol { span, .. }
            | Node::Fraction { span, .. }
            | Node::Root { span, .. }
            | Node::Decorated { span, .. } => span.as_ref(),
        }
    }

    /// The same node without source spans, recursively.
    pub fn without_spans(&self) -> Node {
        match self {
            Node::Symbol {
                symbol, scripts, ..
            } => Node::Symbol {
                symbol: *symbol,
                scripts: scripts.without_spans(),
                span: None,
            },
            Node::Fraction {
                numerator,
                denominator,
                ..
            } => Node::Fraction {
                numerator: numerator.without_spans(),
                denominator: denominator.without_spans(),
                span: None,
            },
            Node::Root {
                index,
                radicand,
                scripts,
                ..
            } => Node::Root {
                index: index.as_ref().map(Row::without_spans),
                radicand: radicand.without_spans(),
                scripts: scripts.without_spans(),
                span: None,
            },
            Node::Decorated {
                decoration,
                body,
                scripts,
                ..
            } => Node::Decorated {
                decoration: *decoration,
                body: body.without_spans(),
                scripts: scripts.without_spans(),
                span: None,
            },
        }
    }
}

impl Scripts {
    fn without_spans(&self) -> Scripts {
        Scripts {
            sub: self.sub.as_ref().map(Row::without_spans),
            sup: self.sup.as_ref().map(Row::without_spans),
        }
    }
}

impl Row {
    /// The same row without source spans, to compare layouts.
    pub fn without_spans(&self) -> Row {
        Row(self.0.iter().map(Node::without_spans).collect())
    }

    /// Number of symbols, counting fraction bars and root signs.
    pub fn symbol_count(&self) -> usize {
        fn scripts(s: &Scripts) -> usize {
            s.sub.as_ref().map_or(0, Row::symbol_count)
                + s.sup.as_ref().map_or(0, Row::symbol_count)
        }
        self.0
            .iter()
            .map(|node| match node {
                Node::Symbol { scripts: s, .. } => 1 + scripts(s),
                Node::Fraction {
                    numerator,
                    denominator,
                    ..
                } => 1 + numerator.symbol_count() + denominator.symbol_count(),
                Node::Root {
                    index,
                    radicand,
                    scripts: s,
                    ..
                } => {
                    1 + index.as_ref().map_or(0, Row::symbol_count)
                        + radicand.symbol_count()
                        + scripts(s)
                }
                Node::Decorated {
                    body, scripts: s, ..
                } => 1 + body.symbol_count() + scripts(s),
            })
            .sum()
    }
}
