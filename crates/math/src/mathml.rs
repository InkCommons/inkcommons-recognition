//! Presentation MathML of a layout, as defined by maths result v1
//! (`docs/spec/math-result.md`).
//!
//! Every element that stands for a symbol carries `data-symbol` with the
//! symbol's index in reading order, the order of [`LabelGraph::from_tree`].
//!
//! [`LabelGraph::from_tree`]: crate::LabelGraph::from_tree

use crate::tree::{Node, Row, Scripts};
use crate::vocabulary::{ScriptPlacement, Symbol, SymbolClass};

/// Namespace of the `math` element.
pub const NAMESPACE: &str = "http://www.w3.org/1998/Math/MathML";

/// One `math` element without white space between elements.
pub fn write(row: &Row) -> String {
    let mut next = 0;
    let children: String = elements(row, &mut next).concat();
    format!("<math xmlns=\"{NAMESPACE}\">{children}</math>")
}

/// Elements of a row, numbering symbols in reading order.
fn elements(row: &Row, next: &mut usize) -> Vec<String> {
    row.0.iter().map(|node| self::node(node, next)).collect()
}

/// A row used as one argument: its single element, or an `mrow`.
fn argument(row: &Row, next: &mut usize) -> String {
    let mut elements = elements(row, next);
    if elements.len() == 1 {
        elements.pop().expect("one element")
    } else {
        format!("<mrow>{}</mrow>", elements.concat())
    }
}

fn take(next: &mut usize) -> usize {
    *next += 1;
    *next - 1
}

fn node(node: &Node, next: &mut usize) -> String {
    match node {
        Node::Symbol {
            symbol, scripts, ..
        } => {
            let base = token(*symbol, take(next));
            attach(base, scripts, symbol.script_placement(), next)
        }
        Node::Fraction {
            numerator,
            denominator,
            ..
        } => {
            let index = take(next);
            let numerator = argument(numerator, next);
            let denominator = argument(denominator, next);
            format!("<mfrac data-symbol=\"{index}\">{numerator}{denominator}</mfrac>")
        }
        Node::Root {
            index: root_index,
            radicand,
            scripts,
            ..
        } => {
            let index = take(next);
            let base = match root_index {
                Some(root_index) => {
                    // Reading order puts the index first, MathML the radicand.
                    let root_index = argument(root_index, next);
                    let radicand = argument(radicand, next);
                    format!("<mroot data-symbol=\"{index}\">{radicand}{root_index}</mroot>")
                }
                None => {
                    let radicand = elements(radicand, next).concat();
                    format!("<msqrt data-symbol=\"{index}\">{radicand}</msqrt>")
                }
            };
            attach(base, scripts, ScriptPlacement::Corner, next)
        }
        Node::Decorated {
            decoration,
            body,
            scripts,
            ..
        } => {
            // Reading order puts the decoration first, MathML the group.
            let mark = token(*decoration, take(next));
            let body = argument(body, next);
            let base = if decoration.is("\\underline") {
                format!("<munder accentunder=\"true\">{body}{mark}</munder>")
            } else {
                format!("<mover accent=\"true\">{body}{mark}</mover>")
            };
            attach(base, scripts, ScriptPlacement::Corner, next)
        }
    }
}

/// Wrap a base with its scripts. Reading order is sub, then sup.
fn attach(base: String, scripts: &Scripts, placement: ScriptPlacement, next: &mut usize) -> String {
    let sub = scripts.sub.as_ref().map(|row| argument(row, next));
    let sup = scripts.sup.as_ref().map(|row| argument(row, next));
    let (one_sub, one_sup, both) = match placement {
        ScriptPlacement::Corner => ("msub", "msup", "msubsup"),
        ScriptPlacement::Limits => ("munder", "mover", "munderover"),
    };
    match (sub, sup) {
        (None, None) => base,
        (Some(sub), None) => format!("<{one_sub}>{base}{sub}</{one_sub}>"),
        (None, Some(sup)) => format!("<{one_sup}>{base}{sup}</{one_sup}>"),
        (Some(sub), Some(sup)) => format!("<{both}>{base}{sub}{sup}</{both}>"),
    }
}

fn token(symbol: Symbol, index: usize) -> String {
    let element = match symbol.class() {
        SymbolClass::Digit => "mn",
        SymbolClass::Latin | SymbolClass::Greek | SymbolClass::Function | SymbolClass::Set => "mi",
        _ if symbol.is("\\lim") || symbol.is("\\infty") || symbol.is("\\partial") => "mi",
        _ => "mo",
    };
    let text = escape(symbol.text());
    format!("<{element} data-symbol=\"{index}\">{text}</{element}>")
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            _ => out.push(c),
        }
    }
    out
}
