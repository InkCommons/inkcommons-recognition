//! Hand-built cases only. Layout remains the source of stroke ownership.
use inkcommons_math::{
    meaning::{export, Abstain, Bars},
    LabelGraph,
};

fn graph(latex: &str) -> LabelGraph {
    LabelGraph::from_latex(latex).unwrap()
}

#[test]
fn export_preserves_structure_and_stroke_links() {
    let mut g = graph(r"t^2+\sqrt{\frac{3}{2+t}}=5");
    for (i, s) in g.symbols.iter_mut().enumerate() {
        s.strokes = vec![i as u32];
    }
    let original = g.clone();
    let pair = export(&g, Bars::Unspecified).unwrap();
    assert_eq!(
        pair.math_json,
        r#"["Equal",["Add",["Power","t",2],["Sqrt",["Divide",3,["Add",2,"t"]]]],5]"#
    );
    assert!(pair.content_mathml.contains(
        r#"<apply><csymbol cd="arith1">root</csymbol><apply><csymbol cd="arith1">divide</csymbol>"#
    ));
    assert!(pair
        .content_mathml
        .contains(r#"</apply><cn type="integer">2</cn></apply>"#));
    assert_eq!(g, original);
}

#[test]
fn scalar_precedence_and_exact_integer_assembly() {
    for (latex, expected) in [
        ("12+3-4", r#"["Subtract",["Add",12,3],4]"#),
        ("-x^2", r#"["Negate",["Power","x",2]]"#),
        ("(a+b)^2", r#"["Power",["Add","a","b"],2]"#),
        (
            r"12^2-3\times x",
            r#"["Subtract",["Power",12,2],["Multiply",3,"x"]]"#,
        ),
        (r"\frac{2}{3}", r#"["Divide",2,3]"#),
    ] {
        assert_eq!(
            export(&graph(latex), Bars::Unspecified).unwrap().math_json,
            expected
        );
    }
}

#[test]
fn bars_require_an_explicit_scalar_interpretation() {
    let g = graph("|x-1|");
    assert_eq!(export(&g, Bars::Unspecified), Err(Abstain::Ambiguous));
    let pair = export(&g, Bars::AbsoluteValue).unwrap();
    assert_eq!(pair.math_json, r#"["Abs",["Subtract","x",1]]"#);
    assert!(pair
        .content_mathml
        .contains(r#"<csymbol cd="arith1">abs</csymbol>"#));
}

#[test]
fn abstain_instead_of_guessing_or_exporting_fragments() {
    for l in [
        "f(x)",
        "||x||",
        "dx",
        "2x",
        "x+",
        "a=b=c",
        "x_i",
        r"\sin^{-1}x",
        r"\vec{u}",
        r"\lVert v\rVert",
        "(x",
        "x)",
        "01",
        "|x",
        "|x=y|",
        "x^{a=b}",
        r"\frac{x=y}{z}",
    ] {
        assert!(export(&graph(l), Bars::AbsoluteValue).is_err(), "{l}");
    }
    let mut g = graph("x+y");
    g.edges.clear();
    assert_eq!(export(&g, Bars::Unspecified), Err(Abstain::InvalidGraph));
    assert_eq!(
        export(&graph(&"(".repeat(180)), Bars::Unspecified),
        Err(Abstain::Limit)
    );
}

#[test]
fn euclidean_norm_retains_vector_dimension_and_stroke_layout() {
    use inkcommons_math::meaning::{export_euclidean, Euclidean};
    let g = graph(r"\lVert\vec{u}-\vec{v}\rVert^2=|x|");
    let original = g.clone();
    assert!(export(&g, Bars::AbsoluteValue).is_err());
    assert!(export_euclidean(&g, Bars::Unspecified, Euclidean::Plane).is_err());
    let m = export_euclidean(&g, Bars::AbsoluteValue, Euclidean::Plane).unwrap();
    assert_eq!(
        m.math_json,
        r#"["Equal",["Power",["Norm",["Subtract","vec2u","vec2v"],2],2],["Abs","x"]]"#
    );
    assert!(m.content_mathml.contains(r#"<apply><csymbol cd="norm1">Euclidean_norm</csymbol><apply><csymbol cd="arith1">minus</csymbol><ci>vec2u</ci><ci>vec2v</ci></apply></apply>"#));
    assert_eq!(g, original);
    let vec3 = |s| {
        export_euclidean(&graph(s), Bars::Unspecified, Euclidean::Space)
            .unwrap()
            .math_json
    };
    assert_eq!(vec3(r"\vec{i}+\vec{j}"), r#"["Add","vec3i","vec3j"]"#);
    assert_eq!(vec3(r"\|\vec{x}\|+x"), r#"["Add",["Norm","vec3x",2],"x"]"#);
    assert_eq!(
        vec3(r"-\vec{x}=\vec{y}"),
        r#"["Equal",["Negate","vec3x"],"vec3y"]"#
    );
    assert_eq!(
        vec3(r"\sqrt{\|\vec{a}\|}"),
        r#"["Sqrt",["Norm","vec3a",2]]"#
    );
}

#[test]
fn vector_context_never_guesses_types_or_norms() {
    use inkcommons_math::meaning::{export_euclidean, Euclidean};
    for input in [
        r"\vec{x}+x",
        r"\vec{x}=1",
        r"\vec{x}^2",
        r"2^{\vec{x}}",
        r"\sqrt{\vec{x}}",
        r"\vec{x}\times\vec{u}",
        r"\vec{x}\cdot\vec{u}",
        r"\frac{\vec{a}}{2}",
        r"\vec{x}_i",
        r"\overrightarrow{AB}",
        r"\overleftarrow{a}",
        r"\vec{u+v}",
        r"|\vec{u}|",
        r"\|a\|",
        r"\|\vec{a}\|_1",
        r"||\vec{a}||",
        r"\lVert\vec{a}|",
        r"\|\vec{a}+\vec{b}\|=\vec{a}",
        r"\|\|\vec{a}\|\|",
    ] {
        assert!(
            export_euclidean(&graph(input), Bars::AbsoluteValue, Euclidean::Plane).is_err(),
            "{input}"
        );
    }
}
