//! Evidence for a leading chain of quantified clauses. This is a soft
//! binder-use signal, never a proof, validity judgement or substitution.
use inkcommons_math::{LabelGraph, Node, Row, Symbol, SymbolClass};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evidence {
    /// Not enough information in this fragment to give positive evidence.
    Unknown,
    /// The headers parse, but a binder may be vacuous (which can be legal).
    Unused,
    /// Every declared variable occurs in a later bound or the predicate.
    Bound,
}

fn bare(n: &Node) -> Option<&'static str> {
    match n {
        Node::Symbol {
            symbol, scripts, ..
        } if scripts.is_empty() => Some(symbol.latex()),
        _ => None,
    }
}

fn name(n: &Node) -> Option<Symbol> {
    match n {
        Node::Symbol {
            symbol, scripts, ..
        } if scripts.is_empty()
            && matches!(symbol.class(), SymbolClass::Latin | SymbolClass::Greek) =>
        {
            Some(*symbol)
        }
        _ => None,
    }
}

fn quant(token: &str) -> bool {
    matches!(token, r"\forall" | r"\exists" | r"\nexists")
}

fn mentions(nodes: &[Node], s: Symbol) -> bool {
    nodes.iter().any(|n| {
        let scripts = match n {
            Node::Symbol {
                symbol, scripts, ..
            } => {
                if *symbol == s {
                    return true;
                }
                scripts
            }
            Node::Root {
                index,
                radicand,
                scripts,
                ..
            } => {
                if index.as_ref().is_some_and(|r| mentions(&r.0, s)) || mentions(&radicand.0, s) {
                    return true;
                }
                scripts
            }
            Node::Decorated { body, scripts, .. } => {
                if mentions(&body.0, s) {
                    return true;
                }
                scripts
            }
            Node::Fraction {
                numerator,
                denominator,
                ..
            } => return mentions(&numerator.0, s) || mentions(&denominator.0, s),
        };
        [&scripts.sub, &scripts.sup]
            .into_iter()
            .flatten()
            .any(|row| mentions(&row.0, s))
    })
}

// French intervals can start with ] and end with [. Only simple endpoints.
fn endpoint(nodes: &[Node]) -> bool {
    let rest = if nodes.first().and_then(bare) == Some("-") {
        &nodes[1..]
    } else {
        nodes
    };
    !rest.is_empty()
        && (matches!(rest,[n] if name(n).is_some())
            || rest
                .iter()
                .all(|n| bare(n).is_some_and(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_digit())))
}

fn domain(nodes: &[Node], pair: bool) -> bool {
    if let [Node::Symbol {
        symbol, scripts, ..
    }] = nodes
    {
        let set = symbol.class() == SymbolClass::Set;
        let named = symbol.class() == SymbolClass::Latin
            && symbol.latex().starts_with(|c: char| c.is_ascii_uppercase());
        if !set && !named {
            return false;
        }
        let single = |r: &Row, token: &str| matches!(r.0.as_slice(),[n] if bare(n)==Some(token));
        if pair {
            return scripts.sub.is_none() && scripts.sup.as_ref().is_some_and(|r| single(r, "2"));
        }
        return scripts.is_empty()
            || (set
                && scripts
                    .sub
                    .as_ref()
                    .is_none_or(|r| single(r, "+") || single(r, "-"))
                && scripts.sup.as_ref().is_none_or(|r| single(r, "*")));
    }
    if let [open, middle @ .., close] = nodes {
        return !pair
            && matches!(bare(open), Some("[" | "]"))
            && matches!(bare(close), Some("[" | "]"))
            && middle
                .iter()
                .position(|n| bare(n) == Some(";"))
                .is_some_and(|i| endpoint(&middle[..i]) && endpoint(&middle[i + 1..]));
    }
    false
}

fn comparison(n: &Node) -> bool {
    matches!(
        bare(n),
        Some("=" | "<" | ">" | r"\neq" | r"\leq" | r"\geq" | r"\in" | r"\notin")
    )
}

fn predicate(nodes: &[Node]) -> bool {
    if nodes.iter().any(|n| bare(n) == Some(",")) {
        return false;
    }
    nodes
        .split(|n| {
            matches!(
                bare(n),
                Some(r"\Rightarrow" | r"\Leftrightarrow" | r"\Leftarrow")
            )
        })
        .all(|clause| {
            let membership = clause
                .iter()
                .position(|n| matches!(bare(n), Some(r"\in" | r"\notin")));
            // A partial interval can lose its separator. Either bracket in
            // the domain still requires both endpoints and both fences.
            if clause.iter().any(|n| bare(n) == Some(";"))
                || membership.is_some_and(|i| {
                    clause[i + 1..]
                        .iter()
                        .any(|n| matches!(bare(n), Some("[" | "]")))
                })
            {
                let Some(i) = membership else {
                    return false;
                };
                return i > 0
                    && !clause[..i].iter().any(|n| bare(n) == Some(";"))
                    && domain(&clause[i + 1..], false);
            }
            clause
                .iter()
                .enumerate()
                .any(|(i, n)| i > 0 && i + 1 < clause.len() && comparison(n))
        })
}

fn inspect(mut rest: &[Node]) -> Option<Evidence> {
    let mut declared = Vec::new();
    let mut all_used = true;
    while let Some(q) = rest.first().and_then(bare).filter(|s| quant(s)) {
        rest = &rest[1..];
        if q == r"\exists" && rest.first().and_then(bare) == Some("!") {
            rest = &rest[1..]
        }
        let pair = rest.first().and_then(bare) == Some("(");
        let mut vars = Vec::new();
        if pair {
            let [_, x, comma, y, close, tail @ ..] = rest else {
                return None;
            };
            if bare(comma) != Some(",") || bare(close) != Some(")") {
                return None;
            }
            vars.extend([name(x)?, name(y)?]);
            rest = tail;
        } else {
            vars.push(name(rest.first()?)?);
            rest = &rest[1..];
        }
        let restriction = bare(rest.first()?)?;
        rest = &rest[1..];
        let end = rest.iter().position(|n| bare(n) == Some(","))?;
        let bound = &rest[..end];
        match restriction {
            r"\in" if domain(bound, pair) => (),
            ">" | "<" | r"\geq" | r"\leq" if !pair && endpoint(bound) => (),
            _ => return None,
        }
        rest = &rest[end + 1..];
        for var in vars {
            if declared.contains(&var) || mentions(bound, var) {
                return None;
            }
            declared.push(var);
            all_used &= mentions(rest, var);
        }
    }
    if declared.is_empty() || !predicate(rest) {
        return None;
    }
    // Avoid interpreting shadowing within a nested formula or script.
    for q in [r"\forall", r"\exists", r"\nexists"] {
        if mentions(rest, Symbol::from_latex(q)?) {
            return None;
        }
    }
    Some(if all_used {
        Evidence::Bound
    } else {
        Evidence::Unused
    })
}

pub fn assess(g: &LabelGraph) -> Evidence {
    if g.symbols.len() > 128 || !g.symbols.iter().any(|s| quant(s.symbol.latex())) {
        return Evidence::Unknown;
    }
    let Ok(tree) = g.to_tree() else {
        return Evidence::Unknown;
    };
    if super::syntax_violations(g) > 0 || !balanced(&tree.0) {
        return Evidence::Unknown;
    }
    inspect(&tree.0).unwrap_or(Evidence::Unknown)
}

fn balanced(nodes: &[Node]) -> bool {
    let mut depth = 0;
    let mut odd_bars = false;
    let row_ok = |r: &Row| balanced(&r.0);
    for n in nodes {
        // Check before ranking. A missing bar must not hide a complete
        // alternative or be paired with a bar in a different operand.
        let scripts = match n {
            Node::Symbol {
                symbol, scripts, ..
            } => {
                if symbol.latex() == "|" {
                    odd_bars = !odd_bars;
                }
                scripts
            }
            Node::Fraction {
                numerator,
                denominator,
                ..
            } => {
                if !row_ok(numerator) || !row_ok(denominator) {
                    return false;
                }
                continue;
            }
            Node::Root {
                index,
                radicand,
                scripts,
                ..
            } => {
                if !index.as_ref().is_none_or(row_ok) || !row_ok(radicand) {
                    return false;
                }
                scripts
            }
            Node::Decorated { body, scripts, .. } => {
                if !row_ok(body) {
                    return false;
                }
                scripts
            }
        };
        if !scripts.sub.as_ref().is_none_or(row_ok) || !scripts.sup.as_ref().is_none_or(row_ok) {
            return false;
        }
        if odd_bars
            && (comparison(n)
                || matches!(
                    bare(n),
                    Some("," | r"\Rightarrow" | r"\Leftarrow" | r"\Leftrightarrow")
                ))
        {
            return false;
        }
        match bare(n) {
            Some("(") => depth += 1,
            Some(")") if depth == 0 => return false,
            Some(")") => depth -= 1,
            _ => (),
        }
    }
    depth == 0 && !odd_bars
}

/// Ordered logical operators including unique existence. The canonical
/// symbol order includes scripts and fractions as well as the main row.
pub fn signature(g: &LabelGraph) -> Vec<&'static str> {
    let mut result = Vec::new();
    for (i, s) in g.symbols.iter().enumerate() {
        let token = s.symbol.latex();
        if token == r"\exists"
            && g.symbols
                .get(i + 1)
                .is_some_and(|s| s.symbol.latex() == "!")
        {
            result.push(r"\exists!");
        } else if quant(token)
            || matches!(
                token,
                r"\neg" | r"\Rightarrow" | r"\Leftrightarrow" | r"\Leftarrow"
            )
        {
            result.push(token);
        }
    }
    result
}

/// Recommend the index of a complete graph in an existing ranked list.
/// Return zero (keep first) on weak evidence, a tie or unsupported input.
/// The caller retains originals, scores, stroke ownership and all alternatives.
pub fn pick(ranked: &[(&LabelGraph, f64)], require_use: bool) -> usize {
    let Some(&(top, score)) = ranked.first() else {
        return 0;
    };
    if ranked.len() > 16
        || score <= 0.
        || ranked.iter().any(|(g, s)| {
            g.symbols.len() > 128 || !(0.0..=1.0).contains(s) || *s > score || g.validate().is_err()
        })
    {
        return 0;
    }
    let relevant = |g: &LabelGraph| match assess(g) {
        Evidence::Bound => true,
        Evidence::Unused => !require_use,
        Evidence::Unknown => false,
    };
    let key = signature(top);
    if !key.first().is_some_and(|s| quant(s) || *s == r"\exists!") || relevant(top) {
        return 0;
    }
    let mut alternatives = ranked
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, (g, s))| *s >= 0.98 * score && signature(g) == key && relevant(g));
    let Some((i, (_, s))) = alternatives.next() else {
        return 0;
    };
    if alternatives.any(|(_, (_, other))| other >= s) {
        return 0;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;
    fn graph(s: &str) -> LabelGraph {
        LabelGraph::from_latex(s).unwrap()
    }

    #[test]
    fn incomplete_absolute_values_cannot_mask_a_complete_alternative() {
        let open = graph(r"\forall u\in D,|u<3");
        let complete = graph(r"\forall u\in D,|u|<3");
        let split = graph(r"\forall u\in D,|u<3\Rightarrow u|>0");
        assert_eq!(assess(&open), Evidence::Unknown);
        assert_eq!(assess(&split), Evidence::Unknown);
        assert_eq!(
            assess(&graph(r"\forall u\in D,\frac{|u}{u|}<3")),
            Evidence::Unknown
        );
        assert_eq!(assess(&graph(r"\forall u\in D,|u|^2<3")), Evidence::Bound);
        assert_eq!(assess(&complete), Evidence::Bound);
        assert_eq!(pick(&[(&open, 1.), (&complete, 0.99)], true), 1);
        assert_eq!(pick(&[(&open, 1.), (&complete, 0.97)], true), 0);
    }

    #[test]
    fn interval_membership_in_the_predicate_does_not_lose_scope() {
        for fences in ["] 0 ; 1 ]", "[ -1 ; 1 [", "[ 0 ; 1 ]", "] 0 ; 1 ["] {
            let top = graph(&format!(
                r"\forall n\in\mathbb{{N}}^*,\frac{{1}}{{n}}\in {fences}"
            ));
            let other = graph(r"\forall n\in\mathbb{N}^*,\frac{1}{n}\in E");
            assert_eq!(assess(&top), Evidence::Bound);
            assert_eq!(pick(&[(&top, 1.), (&other, 0.99)], true), 0);
        }
        for bad in [
            r"\forall x\in D,x\in ]0;]",
            r"\forall x\in D,x\in ]0;1",
            r"\forall x\in D,x>0;1",
        ] {
            assert_eq!(assess(&graph(bad)), Evidence::Unknown);
        }
    }

    #[test]
    fn incomplete_interval_is_not_evidence_for_a_bound_predicate() {
        let complete = graph(r"\forall x\in D,x\in ]0;1[");
        for bad in [
            r"\forall x\in D,x\in ]0",
            r"\forall x\in D,x\notin [0",
            r"\forall x\in D,x\in [0 1]",
            r"\forall x\in D,x\in 0]",
        ] {
            let partial = graph(bad);
            assert_eq!(assess(&partial), Evidence::Unknown, "{bad}");
            assert_eq!(pick(&[(&partial, 1.), (&complete, 0.99)], true), 1);
        }
        let partial = graph(r"\forall x\in D,x\in ]0 \Rightarrow x>0");
        let valid = graph(r"\forall x\in D,x\in ]0;1[ \Rightarrow x>0");
        assert_eq!(assess(&partial), Evidence::Unknown);
        assert_eq!(assess(&valid), Evidence::Bound);
        assert_eq!(pick(&[(&partial, 1.), (&valid, 0.99)], true), 1);
    }

    #[test]
    fn preserve_false_statements_and_unique_existence() {
        let strict = graph(r"\forall r\in E,r<r");
        let equality = graph(r"\forall r\in E,r=r");
        let unique = graph(r"\exists! b\in D,b=6");
        let exists = graph(r"\exists b\in D,b=6");
        let partial = graph(r"\exists! b\in D,b\in ]0");
        for g in [&strict, &equality, &unique, &exists] {
            assert_eq!(assess(g), Evidence::Bound);
        }
        assert_eq!(pick(&[(&strict, 1.), (&equality, 0.99)], true), 0);
        assert_eq!(pick(&[(&unique, 1.), (&exists, 0.99)], true), 0);
        assert_eq!(pick(&[(&partial, 1.), (&exists, 0.99)], true), 0);
        assert_eq!(
            pick(&[(&partial, 1.), (&exists, 0.995), (&unique, 0.99)], true),
            2
        );
    }

    #[test]
    fn checks_binding_including_scripts_and_dependent_bounds() {
        for expr in [
            r"\forall x \in \mathbb{R},\exists y \in \mathbb{N},y>x",
            r"\exists! x \in E,f(x)=3",
            r"\nexists x \in \mathbb{R},x^2<0",
            r"\forall (x,y)\in D^2,f(x)=f(y)\Rightarrow x=y",
            r"\forall \epsilon>0,\exists N\geq 0,\forall n\geq N,|u_n-L|<\epsilon",
            r"\forall n\in\mathbb{N}^*,\frac{1}{n}>0",
            r"\forall x\in ]0;1[, x<0",
            r"\forall x\in E,x\in A\Rightarrow x\in B",
        ] {
            assert_eq!(assess(&graph(expr)), Evidence::Bound, "{expr}");
        }
    }

    #[test]
    fn vacuous_is_weak_evidence_and_unrelated_ink_is_neutral() {
        for expr in [r"\forall x\in E,y>0", r"\exists n>0,\forall x\in D,x=0"] {
            assert_eq!(assess(&graph(expr)), Evidence::Unused);
        }
        for expr in [
            r"x+1=0",
            r"\forall x\in E,",
            r"\forall 1\in E,x>0",
            r"\exists x\in D,\forall x\in E,x=0",
            r"\forall x\in E,x+",
            r"\forall x\in E,x",
            r"\forall x\in E,x=\forall",
            r"\forall x\in E,\exists y\in D,x=y+",
            r"\forall x\in E,x=1,y=2",
            r"\forall x\in E,x=1\Rightarrow y",
        ] {
            assert_eq!(assess(&graph(expr)), Evidence::Unknown, "{expr}");
        }
    }

    #[test]
    fn only_a_close_existing_reading_and_never_a_changed_quantifier() {
        let a = graph(r"\forall x\in E,y>0");
        let b = graph(r"\forall x\in E,x>0");
        let c = graph(r"\exists x\in E,x>0");
        let d = graph(r"\exists ! x\in E,x>0");
        assert_eq!(pick(&[(&a, 1.), (&b, 0.99)], true), 1);
        assert_eq!(pick(&[(&a, 1.), (&b, 0.99)], false), 0);
        for (next, score) in [(&b, 0.97), (&c, 0.99), (&d, 0.99), (&b, f64::NAN)] {
            assert_eq!(pick(&[(&a, 1.), (next, score)], true), 0);
        }
        let other = graph(r"\forall x\in E,z=x");
        assert_eq!(pick(&[(&a, 1.), (&b, 0.99), (&other, 0.99)], true), 0);
        assert_eq!(pick(&[(&b, 1.), (&other, 0.99)], true), 0);
        let falsehood = graph(r"\forall x\in\mathbb{R},x<x");
        assert_eq!(pick(&[(&falsehood, 1.), (&b, 0.99)], true), 0);
    }
}
