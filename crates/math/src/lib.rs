//! Maths formats for InkCommons Recognition: symbol vocabulary v1, the LaTeX
//! subset v1 with its canonical form, layout trees and symbol label graphs.
//!
//! These formats are internal. Generation, metrics and the recogniser share
//! them. They are specified in `docs/spec/math-vocabulary.md` and are not the
//! result contract shared with `inkcommons-core`.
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
mod tree;
mod vocabulary;

pub use graph::{Edge, GraphError, GraphSymbol, LabelGraph, Relation};
pub use tree::{Node, Row, Scripts};
pub use vocabulary::{ScriptPlacement, Symbol, SymbolClass, SymbolInfo, VOCABULARY};
