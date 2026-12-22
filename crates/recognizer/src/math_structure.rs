//! Structural checks of a maths reading.
//!
//! [`violations`] counts layouts that the vocabulary allows but that are
//! almost never written on purpose. They are used to down-weight or reject
//! n-best candidates, never to build a reading.
//!
//! 1. A fraction part (above or below a bar) that is a single binary
//!    operator or relation symbol.
//! 2. A script on an opening delimiter, a binary operator, a relation or
//!    punctuation (closing delimiters take scripts: `[F]_a^b`, `(u_n)_n`).
//! 3. Unbalanced delimiters over the whole formula: as many `(` as `)` and
//!    `\{` as `\}`; an even count of square brackets (French open intervals
//!    `]a, b[` reverse them) (`|` is also a set-builder bar).
//! 4. In a row: a binary operator or relation last; inside a script or fraction part, a
//!    relation or a binary operator other than `+`, `-`, `\pm` first (a main
//!    row may continue a derivation with `=`); two binary operators or
//!    relations in a row unless the second is a sign (`+`, `-`, `\pm`).
//!
//! [`syntax_violations`] is a separate, stricter count for a syntactic
//! validity filter (M8.12 decoding arm). It is self-contained: it repeats the
//! row rules it needs rather than adding to [`violations`], whose count is
//! frozen by the M8.11e rule. In a row:
//!
//! 1. A binary operator or relation followed by a relation or by a binary
//!    operator other than a sign (`x + = y`, `x = \times y`).
//! 2. A binary operator or relation just before a closing group: `)`, `\}`,
//!    `\rVert` (`( x + )`).
//! 3. An opening group, `(`, `\{`, `\lVert`, followed by a relation or a
//!    binary operator other than a sign (`( = x )`).
//! 4. A fraction bar with one part only (an empty numerator or denominator).
//! 5. A binary operator or relation last in a row (not a fraction bar).
//! 6. A factorial `!` first in a row or after a binary operator, a relation
//!    or an opening group.
//! 7. A function or a large operator (`\sum`, `\prod`, `\int`, `\iint`,
//!    `\lim`) last in a row with no argument, scripts aside.
//!
//! Both counts accept a lone sign as the script of a number set (vocabulary
//! v2, amendment 1): `\mathbb{R} _ { + } ^ { * }`, `\mathbb{R} _ { - }`.
//! No v1 graph has a number set, so the frozen count of v1 readings is
//! unchanged.

use inkcommons_math::{LabelGraph, Relation, SymbolClass};

/// Experimental, non-mutating evidence for quantified candidates.
pub mod quantified;
#[cfg(feature = "quantified-suggestions")]
pub mod sentence;

fn binary(latex: &str, class: SymbolClass) -> bool {
    matches!(class, SymbolClass::Relation)
        || matches!(
            latex,
            "+" | "-" | "\\pm" | "\\times" | "\\div" | "\\cdot" | "/"
        )
}

fn sign(latex: &str) -> bool {
    matches!(latex, "+" | "-" | "\\pm")
}

/// Whether `row` is a lone sign written as the subscript or superscript of
/// a number set, `\mathbb{R} _ { + }`: not an operator missing its operand.
fn set_sign(g: &LabelGraph, row: &[usize]) -> bool {
    let [only] = row else {
        return false;
    };
    sign(g.symbols[*only].symbol.latex())
        && g.edges.iter().any(|e| {
            e.child == *only
                && matches!(e.relation, Relation::Sub | Relation::Sup)
                && g.symbols[e.parent].symbol.class() == SymbolClass::Set
        })
}

/// Kinds of violation, in the order of the module documentation.
pub const KINDS: [&str; 4] = ["fraction", "script", "brackets", "row"];

/// Violations of each kind, see the module documentation.
pub fn violations_by_kind(g: &LabelGraph) -> [usize; 4] {
    let mut out = [0; 4];
    let n = g.symbols.len();
    let child = |p: usize, r: Relation| {
        g.edges
            .iter()
            .find(|e| e.parent == p && e.relation == r)
            .map(|e| e.child)
    };
    let has_parent_by =
        |c: usize, r: Relation| g.edges.iter().any(|e| e.child == c && e.relation == r);
    let info = |i: usize| (g.symbols[i].symbol.latex(), g.symbols[i].symbol.class());
    for i in 0..n {
        let (latex, class) = info(i);
        // 1. Fraction parts that are one operator alone.
        if latex == "-" {
            if let (Some(a), Some(b)) = (child(i, Relation::Above), child(i, Relation::Below)) {
                for part in [a, b] {
                    let (l, c) = info(part);
                    let alone = child(part, Relation::Right).is_none()
                        && child(part, Relation::Above).is_none()
                        && child(part, Relation::Below).is_none()
                        && child(part, Relation::Sup).is_none()
                        && child(part, Relation::Sub).is_none();
                    if alone && binary(l, c) {
                        out[0] += 1;
                    }
                }
            }
        }
        // 2. Scripts on delimiters, operators and punctuation.
        let sup = child(i, Relation::Sup).is_some();
        let sub = child(i, Relation::Sub).is_some();
        if sup || sub {
            let opening = matches!(latex, "(" | "[" | "\\{");
            let bad = opening || binary(latex, class) || class == SymbolClass::Punctuation;
            if bad {
                out[1] += 1;
            }
        }
        // 4. Row rules, from each row start (no Right parent).
        if !has_parent_by(i, Relation::Right) {
            let mut row = vec![i];
            while let Some(next) = child(*row.last().unwrap(), Relation::Right) {
                if row.contains(&next) {
                    break;
                }
                row.push(next);
            }
            let first = info(row[0]);
            // Only inside a script or fraction part: a main row may continue
            // a derivation with `=`.
            let nested = g.edges.iter().any(|e| e.child == row[0]);
            if nested && binary(first.0, first.1) && !sign(first.0) {
                out[3] += 1;
            }
            let last = info(*row.last().unwrap());
            // A bar is a fraction when it has parts; a lone `-` ends a row badly.
            let bar = last.0 == "-" && child(*row.last().unwrap(), Relation::Above).is_some();
            if binary(last.0, last.1) && !bar && !set_sign(g, &row) {
                out[3] += 1;
            }
            for w in row.windows(2) {
                let (a, b) = (info(w[0]), info(w[1]));
                let a_bar = a.0 == "-" && child(w[0], Relation::Above).is_some();
                let b_bar = b.0 == "-" && child(w[1], Relation::Above).is_some();
                if binary(a.0, a.1) && !a_bar && binary(b.0, b.1) && !b_bar && !sign(b.0) {
                    out[3] += 1;
                }
            }
        }
    }
    // 3. Delimiter balance.
    let count = |t: &str| g.symbols.iter().filter(|s| s.symbol.latex() == t).count();
    if count("(") != count(")") {
        out[2] += 1;
    }
    if count("\\{") != count("\\}") {
        out[2] += 1;
    }
    if (count("[") + count("]")) % 2 == 1 {
        out[2] += 1;
    }
    out
}

/// Total number of violations, see the module documentation.
pub fn violations(g: &LabelGraph) -> usize {
    violations_by_kind(g).iter().sum()
}

/// Kinds of [`syntax_violations_by_kind`], in the order of the module
/// documentation.
pub const SYNTAX_KINDS: [&str; 7] = [
    "operator-relation",
    "operator-close",
    "open-operator",
    "fraction-part",
    "row-end",
    "factorial",
    "no-argument",
];

/// Syntax violations of each kind, see the module documentation.
pub fn syntax_violations_by_kind(g: &LabelGraph) -> [usize; 7] {
    let mut out = [0; 7];
    let child = |p: usize, r: Relation| {
        g.edges
            .iter()
            .find(|e| e.parent == p && e.relation == r)
            .map(|e| e.child)
    };
    let has_parent_by =
        |c: usize, r: Relation| g.edges.iter().any(|e| e.child == c && e.relation == r);
    let info = |i: usize| (g.symbols[i].symbol.latex(), g.symbols[i].symbol.class());
    let bar = |i: usize| {
        info(i).0 == "-"
            && (child(i, Relation::Above).is_some() || child(i, Relation::Below).is_some())
    };
    // A binary operator or relation that is not a fraction bar.
    let op = |i: usize| {
        let (l, c) = info(i);
        binary(l, c) && !bar(i)
    };
    let opening = |l: &str| matches!(l, "(" | "\\{" | "\\lVert");
    let closing = |l: &str| matches!(l, ")" | "\\}" | "\\rVert");
    for i in 0..g.symbols.len() {
        // 4. A fraction bar with one part.
        if info(i).0 == "-" {
            let above = child(i, Relation::Above).is_some();
            let below = child(i, Relation::Below).is_some();
            if above != below {
                out[3] += 1;
            }
        }
        if has_parent_by(i, Relation::Right) {
            continue;
        }
        let mut row = vec![i];
        while let Some(next) = child(*row.last().unwrap(), Relation::Right) {
            if row.contains(&next) {
                break;
            }
            row.push(next);
        }
        if info(row[0]).0 == "!" {
            out[5] += 1;
        }
        for w in row.windows(2) {
            let (a, b) = (info(w[0]), info(w[1]));
            if op(w[0]) && op(w[1]) && !sign(b.0) {
                out[0] += 1;
            }
            if op(w[0]) && closing(b.0) {
                out[1] += 1;
            }
            if opening(a.0) && op(w[1]) && !sign(b.0) {
                out[2] += 1;
            }
            if b.0 == "!" && (op(w[0]) || opening(a.0)) {
                out[5] += 1;
            }
        }
        let last = *row.last().unwrap();
        let (l, c) = info(last);
        if op(last) && !set_sign(g, &row) {
            out[4] += 1;
        }
        let large = matches!(l, "\\sum" | "\\prod" | "\\int" | "\\iint" | "\\lim");
        if c == SymbolClass::Function || large {
            out[6] += 1;
        }
    }
    out
}

/// Total number of syntax violations, see the module documentation.
pub fn syntax_violations(g: &LabelGraph) -> usize {
    syntax_violations_by_kind(g).iter().sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(latex: &str) -> [usize; 4] {
        violations_by_kind(&LabelGraph::from_latex(latex).unwrap())
    }

    #[test]
    fn well_formed_formulas_pass() {
        for f in [
            "\\frac{a+b}{2}",
            "(x+1)^{2}",
            "x=-3",
            "\\sum_{i=1}^{n}i",
            "]0,1[",
            "|x|",
            "\\lim_{x\\to0}\\frac{\\sin x}{x}=1",
            "f'(x)",
            "n!",
            "-x+y",
            "=x+1",
            "[x]_{0}^{1}",
            "1+\\frac{1}{\\frac{2}{3}}",
        ] {
            assert_eq!(v(f), [0; 4], "{f}");
        }
    }

    #[test]
    fn malformed_formulas_are_counted() {
        assert_eq!(v("\\frac{a}{+}")[0], 1);
        assert_eq!(v("(_{2}x+1)")[1], 1);
        assert_eq!(v("x+^{2}")[1], 1);
        assert_eq!(v("(x+1")[2], 1);
        assert_eq!(v("x+")[3], 1);
        assert_eq!(v("x^{=y}")[3], 1);
        assert_eq!(v("x=\\times y")[3], 1);
    }

    fn syntax(latex: &str) -> [usize; 7] {
        syntax_violations_by_kind(&LabelGraph::from_latex(latex).unwrap())
    }

    #[test]
    fn well_formed_formulas_pass_the_syntax_check() {
        for f in [
            "\\frac{a+b}{2}",
            "(x+1)^{2}",
            "x=-3",
            "\\sum_{i=1}^{n}i",
            "]0;1[",
            "[3;+\\infty[",
            "|x|",
            "\\lim_{x\\to0}\\frac{\\sin x}{x}=1",
            "\\lim_{x\\to+\\infty}e^{-x}=0",
            "f'(x)",
            "n!",
            "9!=362880",
            "(n+1)!=(n+1)\\times n!",
            "\\frac{n!}{k!(n-k)!}",
            "-x+y",
            "=x+1",
            "(-1)^{n}",
            "\\{x:x\\geq2\\}",
            "\\lVert\\vec{u}\\rVert=5",
            "H(p)=\\frac{1}{1+\\tau p}",
            "\\int_{0}^{1}f(x)dx",
            "\\sin^{2}x+\\cos^{2}x=1",
            "\\forall x\\in E,x\\notin F",
            "1+\\frac{1}{\\frac{2}{3}}",
        ] {
            assert_eq!(syntax(f), [0; 7], "{f}");
        }
        // Vocabulary v2, amendment 1: number sets with a sign or `*`, `\arg`,
        // `\ell`, in both counts.
        for f in [
            "\\forall x\\in\\mathbb{R},\\exists n\\in\\mathbb{N},n>x",
            "x\\in\\mathbb{R}_{+}^{*}",
            "\\mathbb{R}_{-}\\cup\\mathbb{R}_{+}=\\mathbb{R}",
            "\\mathbb{Z}^{*}",
            "z\\in\\mathbb{C}^{*}",
            "\\arg(z)=\\frac{\\pi}{4}",
            "\\lim_{x\\to a}f(x)=\\ell",
            "\\mathbb{N}\\subset\\mathbb{Z}\\subset\\mathbb{D}\\subset\\mathbb{Q}",
        ] {
            assert_eq!(syntax(f), [0; 7], "{f}");
            assert_eq!(v(f), [0; 4], "{f}");
        }
    }

    #[test]
    fn malformed_formulas_fail_the_syntax_check() {
        // The live misreading of H(p) = 1 / (1 + tau p).
        assert_eq!(syntax("\\mu(0)=\\frac{1}{1+=q}")[0], 1);
        assert_eq!(syntax("x=\\times y")[0], 1);
        assert_eq!(syntax("(x+)")[1], 1);
        assert_eq!(syntax("(=x)")[2], 1);
        assert_eq!(syntax("x+")[4], 1);
        assert_eq!(syntax("x=+!")[5], 1);
        assert_eq!(syntax("(!)")[5], 1);
        assert_eq!(syntax("y=\\sin")[6], 1);
        assert_eq!(syntax("\\sum_{i=1}^{n}")[6], 1);
        assert_eq!(syntax("y=\\arg")[6], 1);
        // A lone sign is a script of a number set only.
        assert_eq!(syntax("x_{+}")[4], 1);
        assert_eq!(syntax("\\mathbb{R}_{+=}")[0], 1);
        // The frozen count is unchanged by the syntax check.
        assert_eq!(violations(&LabelGraph::from_latex("(x+)").unwrap()), 0);
    }
}
