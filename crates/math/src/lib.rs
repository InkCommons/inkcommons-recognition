//! Maths formats for InkCommons Recognition: symbol vocabularies v1 and v2, the
//! LaTeX subsets with their canonical form, layout trees, symbol label graphs and
//! the presentation MathML of maths result v1.
//!
//! These formats are internal. Generation, metrics and the recogniser share
//! them. They are specified in `docs/spec/math-vocabulary.md`. The result
//! contract shared with `inkcommons-core` (`docs/spec/math-result.md`) uses
//! [`LabelGraph::canonical_latex`] and [`LabelGraph::mathml`] as its reference
//! writers.
//!
//! ```
//! use inkcommons_math::{latex, LabelGraph};
//!
//! assert_eq!(latex::normalize(r"\frac12 + x_i^2").unwrap(), r"\frac { 1 } { 2 } + x _ { i } ^ { 2 }");
//! let graph = LabelGraph::from_latex(r"\sqrt{x}").unwrap();
//! assert_eq!(graph.canonical_latex().unwrap(), r"\sqrt { x }");
//! ```
//!
//! The crate has no dependencies and builds for `wasm32-unknown-unknown`.

#![forbid(unsafe_code)]

mod graph;
pub mod latex;
pub mod lg;
pub mod mathml;
pub mod meaning;
mod tree;
mod vocabulary;

pub use graph::{Edge, GraphError, GraphSymbol, LabelGraph, Relation};
pub use tree::{Node, Row, Scripts};
pub use vocabulary::{ScriptPlacement, Symbol, SymbolClass, SymbolInfo, Version, VOCABULARY};
