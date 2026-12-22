//! Optional scalar or Euclidean interpretation of a validated symbol label graph.
//!
//! The layout stays authoritative. This export performs no simplification,
//! domain checking or evaluation. See `docs/spec/math-meaning.md`.
use crate::{LabelGraph, Node, Row, Scripts};

/// An explicit choice by the caller, never inferred from two vertical strokes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Bars {
    /// Leave single bars ambiguous.
    Unspecified,
    /// Interpret balanced single bars as scalar absolute value.
    AbsoluteValue,
}

/// All arrow variables in one interpretation share this real Euclidean space.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Euclidean {
    /// Two real coordinates.
    Plane,
    /// Three real coordinates.
    Space,
}

/// No partial semantic output is returned on failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Abstain {
    /// Broken tree or invalid stroke ownership.
    InvalidGraph,
    /// More than one plausible reading (including juxtaposition).
    Ambiguous,
    /// Outside the selected fragment, or incomplete syntax.
    Unsupported,
    /// Symbol, nesting or exact integer limit reached.
    Limit,
}

/// Two serializations of the same interpretation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meaning {
    /// MathJSON expression, without evaluation.
    pub math_json: String,
    /// Strict Content MathML using OpenMath content symbols.
    pub content_mathml: String,
}

type Result<T> = std::result::Result<T, Abstain>;

#[derive(Clone, Copy)]
enum Op {
    Equal,
    Add,
    Subtract,
    Negate,
    Multiply,
    Divide,
    Power,
    Root,
    Abs,
    Norm,
}

impl Op {
    fn names(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Equal => ("Equal", "relation1", "eq"),
            Self::Add => ("Add", "arith1", "plus"),
            Self::Subtract => ("Subtract", "arith1", "minus"),
            Self::Negate => ("Negate", "arith1", "unary_minus"),
            Self::Multiply => ("Multiply", "arith1", "times"),
            Self::Divide => ("Divide", "arith1", "divide"),
            Self::Power => ("Power", "arith1", "power"),
            Self::Root => ("Sqrt", "arith1", "root"),
            Self::Abs => ("Abs", "arith1", "abs"),
            Self::Norm => ("Norm", "norm1", "Euclidean_norm"),
        }
    }
}

enum Expr {
    Number(u32),
    Variable(char),
    Vector(char),
    Apply(Op, Vec<Expr>),
}

#[derive(PartialEq, Eq)]
enum Kind {
    Scalar,
    Vector,
    Statement,
}

impl Expr {
    // Validate the entire expression before writing either projection.
    fn kind(&self, space: Option<Euclidean>) -> Result<Kind> {
        use Kind::{Scalar, Statement, Vector};
        let (op, args) = match self {
            Self::Variable(_) | Self::Number(_) => return Ok(Scalar),
            Self::Vector(_) if space.is_some() => return Ok(Vector),
            Self::Vector(_) => return Err(Abstain::Unsupported),
            Self::Apply(op, args) => (op, args),
        };
        let left = args[0].kind(space)?;
        let right = args.get(1).map(|v| v.kind(space)).transpose()?;
        match op {
            Op::Norm if space.is_some() && left == Vector => Ok(Scalar),
            Op::Root | Op::Abs if left == Scalar => Ok(Scalar),
            Op::Negate => Ok(left),
            Op::Equal if right.as_ref() == Some(&left) => Ok(Statement),
            Op::Add | Op::Subtract if right.as_ref() == Some(&left) => Ok(left),
            Op::Multiply | Op::Divide | Op::Power if left == Scalar && right == Some(Scalar) => {
                Ok(Scalar)
            }
            _ => Err(Abstain::Unsupported),
        }
    }

    fn emit(&self, json: &mut String, xml: &mut String, space: Option<Euclidean>) {
        match self {
            Self::Vector(c) => {
                let dimension = match space.expect("validated vector space") {
                    Euclidean::Plane => 2,
                    Euclidean::Space => 3,
                };
                json.push_str(&format!("\"vec{dimension}{c}\""));
                xml.push_str(&format!("<ci>vec{dimension}{c}</ci>"));
            }
            Self::Variable(c) => {
                // Variables are single ASCII letters, never input markup.
                json.push_str(&format!("\"{c}\""));
                xml.push_str(&format!("<ci>{c}</ci>"));
            }
            Self::Number(n) => {
                json.push_str(&n.to_string());
                xml.push_str(&format!("<cn type=\"integer\">{n}</cn>"));
            }
            Self::Apply(op, args) => {
                let (head, cd, name) = op.names();
                json.push_str(&format!("[\"{head}\""));
                xml.push_str(&format!("<apply><csymbol cd=\"{cd}\">{name}</csymbol>"));
                for arg in args {
                    json.push(',');
                    arg.emit(json, xml, space);
                }
                if matches!(op, Op::Root) {
                    xml.push_str(r#"<cn type="integer">2</cn>"#);
                } else if matches!(op, Op::Norm) {
                    json.push_str(",2");
                }
                xml.push_str("</apply>");
                json.push(']');
            }
        }
    }
}

/// Read explicit scalar arithmetic with at most one top-level equality.
/// A failed interpretation leaves the graph and its presentation available.
pub fn export(graph: &LabelGraph, bars: Bars) -> Result<Meaning> {
    interpret(graph, bars, None)
}

/// Interpret single-letter right arrows as vector variables and explicit
/// v2 double fences as Euclidean norms. Scalar bars remain a separate opt-in.
pub fn export_euclidean(graph: &LabelGraph, bars: Bars, space: Euclidean) -> Result<Meaning> {
    interpret(graph, bars, Some(space))
}

fn interpret(graph: &LabelGraph, bars: Bars, space: Option<Euclidean>) -> Result<Meaning> {
    if graph.symbols.len() > 128 {
        return Err(Abstain::Limit);
    }
    let tree = graph.to_tree().map_err(|_| Abstain::InvalidGraph)?;
    let expr = parse(&tree, bars, 0)?;
    expr.kind(space)?;
    let mut math_json = String::new();
    let mut content_mathml = String::from(r#"<math xmlns="http://www.w3.org/1998/Math/MathML">"#);
    expr.emit(&mut math_json, &mut content_mathml, space);
    content_mathml.push_str("</math>");
    Ok(Meaning {
        math_json,
        content_mathml,
    })
}

fn parse(row: &Row, bars: Bars, depth: usize) -> Result<Expr> {
    // Two adjacent single strokes could be a norm. A scalar opt-in only
    // disambiguates single fences, even when the layout uses v1 labels.
    if row.0.windows(2).any(|pair| {
        pair.iter()
            .all(|n| matches!(n, Node::Symbol { symbol, .. } if symbol.latex() == "|"))
    }) {
        return Err(Abstain::Ambiguous);
    }
    let mut p = Parser { rest: &row.0, bars };
    let mut expr = p.sum(depth)?;
    if depth == 0 && p.take("=") {
        expr = Expr::Apply(Op::Equal, vec![expr, p.sum(depth)?]);
    }
    if !p.rest.is_empty() {
        return Err(Abstain::Ambiguous);
    }
    Ok(expr)
}

struct Parser<'a> {
    rest: &'a [Node],
    bars: Bars,
}
impl<'a> Parser<'a> {
    fn take(&mut self, token: &str) -> bool {
        if matches!(self.rest.first(),Some(Node::Symbol{symbol,scripts,..}) if symbol.latex()==token && scripts==&Scripts::default())
        {
            self.rest = &self.rest[1..];
            true
        } else {
            false
        }
    }

    fn sum(&mut self, depth: usize) -> Result<Expr> {
        if depth > 16 {
            return Err(Abstain::Limit);
        }
        let mut expr = self.product(depth)?;
        loop {
            let op = if self.take("+") {
                Op::Add
            } else if self.take("-") {
                Op::Subtract
            } else {
                break;
            };
            expr = Expr::Apply(op, vec![expr, self.product(depth)?]);
        }
        Ok(expr)
    }

    fn product(&mut self, depth: usize) -> Result<Expr> {
        let mut expr = self.factor(depth)?;
        loop {
            let op = if self.take(r"\times") || self.take(r"\cdot") {
                Op::Multiply
            } else if self.take("/") {
                Op::Divide
            } else {
                break;
            };
            expr = Expr::Apply(op, vec![expr, self.factor(depth)?]);
        }
        Ok(expr)
    }

    fn next(&mut self) -> Result<&'a Node> {
        let (node, rest) = self.rest.split_first().ok_or(Abstain::Unsupported)?;
        self.rest = rest;
        Ok(node)
    }

    fn factor(&mut self, depth: usize) -> Result<Expr> {
        let negative = self.take("-");
        let (mut value, scripts) = match self.next()? {
            Node::Symbol {
                symbol, scripts, ..
            } => {
                let name = symbol.latex();
                match name {
                    "(" | "|" | r"\lVert" if scripts.is_empty() => {
                        if name == "|" && self.bars == Bars::Unspecified {
                            return Err(Abstain::Ambiguous);
                        }
                        let inner = self.sum(depth + 1)?;
                        let (close, op) = match name {
                            "(" => (")", None),
                            "|" => ("|", Some(Op::Abs)),
                            _ => (r"\rVert", Some(Op::Norm)),
                        };
                        let Node::Symbol {
                            symbol, scripts, ..
                        } = self.next()?
                        else {
                            return Err(Abstain::Unsupported);
                        };
                        if symbol.latex() != close {
                            return Err(Abstain::Unsupported);
                        }
                        (
                            match op {
                                None => inner,
                                Some(op) => Expr::Apply(op, vec![inner]),
                            },
                            Some(scripts),
                        )
                    }
                    _ if name.len() == 1 && name.as_bytes()[0].is_ascii_alphabetic() => {
                        (Expr::Variable(name.as_bytes()[0] as char), Some(scripts))
                    }
                    _ if digit(name).is_some() => {
                        let mut n = digit(name).unwrap();
                        let mut last = scripts;
                        while let Some(Node::Symbol {
                            symbol, scripts, ..
                        }) = self.rest.first()
                        {
                            let Some(d) = digit(symbol.latex()) else {
                                break;
                            };
                            if n == 0 || last != &Scripts::default() {
                                return Err(Abstain::Ambiguous);
                            }
                            n = n
                                .checked_mul(10)
                                .and_then(|v| v.checked_add(d))
                                .ok_or(Abstain::Limit)?;
                            last = scripts;
                            self.rest = &self.rest[1..];
                        }
                        (Expr::Number(n), Some(last))
                    }
                    _ => return Err(Abstain::Unsupported),
                }
            }
            Node::Decorated {
                decoration,
                body,
                scripts,
                ..
            } if decoration.latex() == r"\overrightarrow" && scripts.is_empty() => {
                let [Node::Symbol {
                    symbol,
                    scripts: inner,
                    ..
                }] = body.0.as_slice()
                else {
                    return Err(Abstain::Ambiguous);
                };
                if !inner.is_empty() {
                    return Err(Abstain::Unsupported);
                }
                let letter = match symbol.latex() {
                    r"\imath" => 'i',
                    r"\jmath" => 'j',
                    s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphabetic() => {
                        s.as_bytes()[0] as char
                    }
                    _ => return Err(Abstain::Unsupported),
                };
                (Expr::Vector(letter), None)
            }
            Node::Fraction {
                numerator,
                denominator,
                ..
            } => (
                Expr::Apply(
                    Op::Divide,
                    vec![
                        parse(numerator, self.bars, depth + 1)?,
                        parse(denominator, self.bars, depth + 1)?,
                    ],
                ),
                None,
            ),
            Node::Root {
                index: None,
                radicand,
                scripts,
                ..
            } => (
                Expr::Apply(Op::Root, vec![parse(radicand, self.bars, depth + 1)?]),
                Some(scripts),
            ),
            _ => return Err(Abstain::Unsupported),
        };
        if let Some(s) = scripts {
            if s.sub.is_some() {
                return Err(Abstain::Ambiguous);
            }
            if let Some(sup) = &s.sup {
                value = Expr::Apply(Op::Power, vec![value, parse(sup, self.bars, depth + 1)?]);
            }
        }
        Ok(if negative {
            Expr::Apply(Op::Negate, vec![value])
        } else {
            value
        })
    }
}

fn digit(name: &str) -> Option<u32> {
    if name.len() != 1 {
        return None;
    }
    name.chars().next()?.to_digit(10)
}
