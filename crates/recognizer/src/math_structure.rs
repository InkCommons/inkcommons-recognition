//! Structural checks of a maths reading (exploration, 2026-12-19).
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

use inkcommons_math::{LabelGraph, Relation, SymbolClass};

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
            if binary(last.0, last.1) && !bar {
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
            "\\frac{\\frac{a}{b}}{c}",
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
}
