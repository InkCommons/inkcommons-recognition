//! Object-relation `.lg` text files, as written by CROHME tools and `lgeval`.
//!
//! ```text
//! # comment
//! O, s0, x, 1.0, 0
//! O, s1, 2, 1.0, 1
//! R, s0, s1, Sup, 1.0
//! ```
//!
//! `O` lines give an object identifier, its label, a weight and stroke
//! ordinals. `R` (or `EO`) lines give a parent, a child, a relation and a
//! weight. Symbols keep the order of their `O` lines. The comma symbol is
//! labelled `COMMA`.

use core::fmt;
use std::collections::BTreeMap;

use crate::graph::{Edge, GraphSymbol, LabelGraph, Relation};
use crate::vocabulary::Symbol;

/// Why a `.lg` text could not be read. `line` is one-based.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LgError {
    UnsupportedLine { line: usize },
    MissingField { line: usize },
    UnknownLabel { line: usize, label: String },
    UnknownRelation { line: usize, relation: String },
    UnknownObject { line: usize, id: String },
    DuplicateObject { line: usize, id: String },
    BadNumber { line: usize, field: String },
}

impl fmt::Display for LgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LgError::UnsupportedLine { line } => {
                write!(f, "line {line}: expected an O, R or EO line")
            }
            LgError::MissingField { line } => write!(f, "line {line}: missing field"),
            LgError::UnknownLabel { line, label } => {
                write!(f, "line {line}: unknown symbol label {label:?}")
            }
            LgError::UnknownRelation { line, relation } => {
                write!(f, "line {line}: unknown relation {relation:?}")
            }
            LgError::UnknownObject { line, id } => write!(f, "line {line}: unknown object {id:?}"),
            LgError::DuplicateObject { line, id } => {
                write!(f, "line {line}: object {id:?} defined twice")
            }
            LgError::BadNumber { line, field } => {
                write!(f, "line {line}: {field:?} is not a number")
            }
        }
    }
}

impl std::error::Error for LgError {}

/// Write a graph. Objects are named `s0`, `s1` and so on, by symbol index.
pub fn write(graph: &LabelGraph) -> String {
    let mut out = String::from("# InkCommons maths label graph, vocabulary v1\n");
    for (index, symbol) in graph.symbols.iter().enumerate() {
        out.push_str(&format!("O, s{index}, {}, 1.0", symbol.symbol.lg_label()));
        for stroke in &symbol.strokes {
            out.push_str(&format!(", {stroke}"));
        }
        out.push('\n');
    }
    for edge in &graph.edges {
        out.push_str(&format!(
            "R, s{}, s{}, {}, 1.0\n",
            edge.parent, edge.child, edge.relation
        ));
    }
    out
}

/// Read a graph. The result is not validated: call [`LabelGraph::validate`].
pub fn read(text: &str) -> Result<LabelGraph, LgError> {
    let mut graph = LabelGraph::default();
    let mut ids = BTreeMap::new();
    let mut relations = Vec::new();
    for (number, raw) in text.lines().enumerate() {
        let line = number + 1;
        let content = raw.trim();
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = content.split(',').map(str::trim).collect();
        let field = |i: usize| fields.get(i).copied().ok_or(LgError::MissingField { line });
        let weight = |i: usize| {
            let value = field(i)?;
            value
                .parse::<f64>()
                .map(|_| ())
                .map_err(|_| LgError::BadNumber {
                    line,
                    field: value.to_string(),
                })
        };
        match fields[0] {
            "O" => {
                let id = field(1)?;
                let label = field(2)?;
                let symbol = Symbol::from_lg_label(label).ok_or(LgError::UnknownLabel {
                    line,
                    label: label.to_string(),
                })?;
                weight(3)?;
                let strokes = fields[4..]
                    .iter()
                    .filter(|s| !s.is_empty())
                    .map(|s| {
                        s.parse::<u32>().map_err(|_| LgError::BadNumber {
                            line,
                            field: s.to_string(),
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                if ids.insert(id.to_string(), graph.symbols.len()).is_some() {
                    return Err(LgError::DuplicateObject {
                        line,
                        id: id.to_string(),
                    });
                }
                graph.symbols.push(GraphSymbol {
                    symbol,
                    strokes,
                    source: None,
                });
            }
            "R" | "EO" => {
                let relation = Relation::from_name(field(3)?).ok_or(LgError::UnknownRelation {
                    line,
                    relation: field(3)?.to_string(),
                })?;
                weight(4)?;
                relations.push((line, field(1)?.to_string(), field(2)?.to_string(), relation));
            }
            _ => return Err(LgError::UnsupportedLine { line }),
        }
    }
    for (line, parent, child, relation) in relations {
        let index = |id: &String| {
            ids.get(id).copied().ok_or(LgError::UnknownObject {
                line,
                id: id.clone(),
            })
        };
        graph.edges.push(Edge {
            parent: index(&parent)?,
            child: index(&child)?,
            relation,
        });
    }
    Ok(graph)
}
