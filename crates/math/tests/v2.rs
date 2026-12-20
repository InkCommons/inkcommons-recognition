//! Vocabulary v2 (ADR 0039): spellings, decorations and their label-graph
//! rules, and v1 read as it was specified.

use inkcommons_math::latex::{self, ParseError};
use inkcommons_math::{Edge, GraphError, GraphSymbol, LabelGraph, Relation, Symbol, Version};

fn norm(source: &str) -> String {
    latex::normalize(source).unwrap_or_else(|e| panic!("{source}: {e}"))
}

fn norm_err(source: &str) -> bool {
    latex::normalize(source).is_err()
}

fn sym(token: &str) -> Symbol {
    Symbol::from_latex(token).unwrap_or_else(|| panic!("{token} is in the vocabulary"))
}

#[test]
fn one_arrow_two_spellings() {
    for (input, expected) in [
        (r"\vec u", r"\vec { u }"),
        (r"\vec{u}", r"\vec { u }"),
        (r"\overrightarrow{u}", r"\vec { u }"),
        (r"\vec{AB}", r"\overrightarrow { A B }"),
        (r"\overrightarrow{AB}", r"\overrightarrow { A B }"),
        (r"\overleftarrow{AB}", r"\overleftarrow { A B }"),
        (r"\overleftarrow{u}", r"\overleftarrow { u }"),
        (r"\vec{u_1}", r"\overrightarrow { u _ { 1 } }"),
        (r"\vec{e}_x", r"\vec { e } _ { x }"),
        (r"\vec{u}^2", r"\vec { u } ^ { 2 }"),
    ] {
        assert_eq!(norm(input), expected, "{input}");
        assert_eq!(norm(expected), expected, "{expected} is canonical");
    }
}

#[test]
fn input_only_spellings() {
    for (input, expected) in [
        // Bold has no handwritten form: a bold letter is a vector.
        (r"\mathbf{u}", r"\vec { u }"),
        (r"\boldsymbol{u}", r"\vec { u }"),
        (r"\vec{\mathbf{u}}", r"\vec { u }"),
        (r"\mathbf{AB}", r"\overrightarrow { A B }"),
        // Norms.
        (r"\|\vec{u}\|", r"\lVert \vec { u } \rVert"),
        (r"\Vert u \Vert", r"\lVert u \rVert"),
        (r"\left\Vert u \right\Vert^2", r"\lVert u \rVert ^ { 2 }"),
        (r"\left\| u \right\|", r"\lVert u \rVert"),
        ("‖u‖ + ‖v‖", r"\lVert u \rVert + \lVert v \rVert"),
        (r"\lVert u \rVert", r"\lVert u \rVert"),
        // Unit vectors are dotless.
        (r"\vec{i}", r"\vec { \imath }"),
        (r"\vec{j}", r"\vec { \jmath }"),
        (r"\vec\imath", r"\vec { \imath }"),
        // Other names.
        (r"\lnot p", r"\neg p"),
        (r"E \owns x", r"E \ni x"),
        (r"E \not\owns x", r"E \not\ni x"),
        (r"E \not\ni x", r"E \not\ni x"),
        (r"x \not\in E", r"x \notin E"),
        (r"\not\exists x", r"\nexists x"),
        (
            r"a \larr b \lArr c \lrarr d",
            r"a \leftarrow b \Leftarrow c \leftrightarrow d",
        ),
        // `\lrArr` is the double arrow ⇔ in the input tools that define it.
        (r"a \lrArr b", r"a \Leftrightarrow b"),
        (r"f \colon x", r"f : x"),
        (r"p \implies q \iff r", r"p \Rightarrow q \Leftrightarrow r"),
        (r"\operatorname{arcsin} x", r"\arcsin x"),
        // Characters.
        ("∀ x ∈ E , ∃ y ∉ F", r"\forall x \in E , \exists y \notin F"),
        (
            "A ∪ B ∩ C ⊂ D ⊆ E",
            r"A \cup B \cap C \subset D \subseteq E",
        ),
        (
            "p ⇒ q ⇔ r ⇐ s ← t ↔ u ¬ v",
            r"p \Rightarrow q \Leftrightarrow r \Leftarrow s \leftarrow t \leftrightarrow u \neg v",
        ),
        (
            "∂ ∬ ∧ ⊥ ∄ ∋ ∌ ∁",
            r"\partial \iint \wedge \perp \nexists \ni \not\ni \complement",
        ),
        ("ζ η Γ Ψ ϑ ς", r"\zeta \eta \Gamma \Psi \vartheta \varsigma"),
        ("ϵ ϕ", r"\epsilon \phi"),
        ("( x ; y )", r"( x ; y )"),
        // Amendment 1: number sets, ℓ, the asterisk and arg.
        (r"\mathbb{R}", r"\mathbb{R}"),
        (r"\mathbb R_+^*", r"\mathbb{R} _ { + } ^ { * }"),
        (r"\mathbb{ Z }^\ast", r"\mathbb{Z} ^ { * }"),
        (
            r"\N \subset \Z \subset \D \subset \Q \subset \R \subset \C",
            r"\mathbb{N} \subset \mathbb{Z} \subset \mathbb{D} \subset \mathbb{Q} \subset \mathbb{R} \subset \mathbb{C}",
        ),
        (
            "∀ x ∈ ℝ , ∃ n ∈ ℕ",
            r"\forall x \in \mathbb{R} , \exists n \in \mathbb{N}",
        ),
        (
            "ℤ ℚ ℂ 𝔻 ℓ z ∗",
            r"\mathbb{Z} \mathbb{Q} \mathbb{C} \mathbb{D} \ell z *",
        ),
        (
            r"\lim_{x\to a} f(x) = \ell",
            r"\lim _ { x \to a } f ( x ) = \ell",
        ),
        (r"\operatorname{arg} z", r"\arg z"),
        (
            r"\arg(z) = \frac{\pi}{4}",
            r"\arg ( z ) = \frac { \pi } { 4 }",
        ),
        // Spacing commands stay spacing: `\;` is not `;`.
        (r"a\;b\:c", "a b c"),
    ] {
        assert_eq!(norm(input), expected, "{input}");
        assert_eq!(norm(expected), expected, "{expected} is canonical");
    }
}

#[test]
fn v1_is_read_as_specified() {
    let v1 = |s: &str| latex::normalize_version(s, Version::V1);
    assert_eq!(v1(r"f^\prime").unwrap(), r"f ^ { ' }");
    assert_eq!(v1(r"f^{\doubleprime}").unwrap(), r"f ^ { ' ' }");
    assert_eq!(norm(r"f^\prime"), r"f '");
    assert_eq!(
        v1(r"x \in E"),
        Err(ParseError::UnknownCommand {
            name: "in".into(),
            at: 2
        })
    );
    assert_eq!(
        v1("x ∈ E"),
        Err(ParseError::UnsupportedCharacter {
            character: '∈',
            at: 2
        })
    );
    assert!(v1(r"\vec{u}").is_err());
    assert!(v1(r"\|u\|").is_err());
    assert!(v1(r"\mathbf{u}").is_err());
    assert!(v1(r"\operatorname{arcsin} x").is_err());
    assert!(v1(r#"\char"2200"#).is_err());
    for s in [
        r"\mathbb{R}",
        r"\R",
        "ℝ",
        r"\ell",
        "x * y",
        r"\ast",
        r"\arg z",
    ] {
        assert!(v1(s).is_err(), "{s}");
    }
    // Only the six number sets are blackboard symbols.
    for s in [r"\mathbb{K}", r"\mathbb{RR}", r"\mathbb", r"\mathbb{}"] {
        assert!(norm_err(s), "{s}");
    }
    // v1 formulas without primes read the same in both versions.
    for f in [
        r"\frac { a + b } { 2 } \geq \sqrt { a b }",
        r"\int _ { 0 } ^ { 1 } f ( x ) d x",
        r"f ' ( x ) = 2 x",
    ] {
        assert_eq!(v1(f).unwrap(), norm(f));
    }
}

#[test]
fn decorations_link_by_below_or_above() {
    let g = LabelGraph::from_latex(r"\overrightarrow { A B } _ { 1 }").unwrap();
    let labels: Vec<&str> = g.symbols.iter().map(|s| s.symbol.latex()).collect();
    assert_eq!(labels, [r"\overrightarrow", "A", "B", "1"]);
    let mut edges = g.edges.clone();
    edges.sort();
    let e = |parent, child, relation| Edge {
        parent,
        child,
        relation,
    };
    assert_eq!(
        edges,
        [
            e(0, 1, Relation::Below),
            e(0, 3, Relation::Sub),
            e(1, 2, Relation::Right),
        ]
    );
    let under = LabelGraph::from_latex(r"\underline { x }").unwrap();
    assert_eq!(under.edges, [e(0, 1, Relation::Above)]);
    let over = LabelGraph::from_latex(r"\overline { z }").unwrap();
    assert_eq!(over.edges, [e(0, 1, Relation::Below)]);
    for latex in [
        r"\overrightarrow { A B } _ { 1 }",
        r"\lVert \vec { u } \rVert ^ { 2 }",
        r"\overline { z + 1 } = \overline { z } + 1",
        r"\underline { x } ^ { 2 }",
    ] {
        let g = LabelGraph::from_latex(latex).unwrap();
        assert!(g.is_canonical().unwrap(), "{latex}");
        assert_eq!(g.canonical_latex().unwrap(), latex);
    }
}

fn graph(labels: &[&str], edges: &[(usize, usize, Relation)]) -> LabelGraph {
    LabelGraph {
        symbols: labels
            .iter()
            .map(|l| GraphSymbol {
                symbol: sym(l),
                strokes: Vec::new(),
                source: None,
            })
            .collect(),
        edges: edges
            .iter()
            .map(|&(parent, child, relation)| Edge {
                parent,
                child,
                relation,
            })
            .collect(),
    }
}

#[test]
fn decoration_rules() {
    use Relation::*;
    let arrow = r"\overrightarrow";
    // No group: invalid.
    assert_eq!(
        graph(&[arrow], &[]).to_tree(),
        Err(GraphError::MissingDecorated { symbol: 0 })
    );
    // Wrong side.
    assert_eq!(
        graph(&[arrow, "u"], &[(0, 1, Above)]).to_tree(),
        Err(GraphError::InvalidRelation {
            symbol: 0,
            relation: Above
        })
    );
    assert_eq!(
        graph(&[r"\underline", "u"], &[(0, 1, Below)]).to_tree(),
        Err(GraphError::InvalidRelation {
            symbol: 0,
            relation: Below
        })
    );
    // No Inside.
    assert_eq!(
        graph(&[arrow, "u", "v"], &[(0, 1, Below), (0, 2, Inside)]).to_tree(),
        Err(GraphError::InvalidRelation {
            symbol: 0,
            relation: Inside
        })
    );
    // Scripts attach to the decorated group.
    let g = graph(&[arrow, "e", "x"], &[(0, 1, Below), (0, 2, Sub)]);
    assert_eq!(g.canonical_latex().unwrap(), r"\vec { e } _ { x }");
    // A lone bar below a group stays an incomplete fraction, not an overline.
    assert_eq!(
        graph(&["-", "z"], &[(0, 1, Below)]).to_tree(),
        Err(GraphError::IncompleteFraction { symbol: 0 })
    );
    // \iint takes limits like \int.
    let g = graph(&[r"\iint", "D"], &[(0, 1, Below)]);
    assert_eq!(g.canonical_latex().unwrap(), r"\iint _ { D }");
}
