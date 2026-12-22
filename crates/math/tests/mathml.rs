use inkcommons_math::{mathml, LabelGraph, Relation, Symbol};

const M: &str = r#"<math xmlns="http://www.w3.org/1998/Math/MathML">"#;

fn mathml(latex: &str) -> String {
    let graph = LabelGraph::from_latex(latex).unwrap();
    let out = graph.mathml().unwrap();
    assert_eq!(
        out,
        mathml::write(&inkcommons_math::latex::parse(latex).unwrap())
    );
    out.strip_prefix(M)
        .and_then(|s| s.strip_suffix("</math>"))
        .unwrap()
        .to_string()
}

#[test]
fn specification_example() {
    let graph = LabelGraph::from_latex("x ^ { 2 } + 1").unwrap();
    assert_eq!(
        graph.mathml().unwrap(),
        r#"<math xmlns="http://www.w3.org/1998/Math/MathML"><msup><mi data-symbol="0">x</mi><mn data-symbol="1">2</mn></msup><mo data-symbol="2">+</mo><mn data-symbol="3">1</mn></math>"#
    );
}

#[test]
fn tokens() {
    assert_eq!(mathml("7"), r#"<mn data-symbol="0">7</mn>"#);
    assert_eq!(mathml(r"\alpha"), r#"<mi data-symbol="0">α</mi>"#);
    assert_eq!(mathml(r"\sin"), r#"<mi data-symbol="0">sin</mi>"#);
    assert_eq!(mathml(r"\lim"), r#"<mi data-symbol="0">lim</mi>"#);
    assert_eq!(mathml(r"\infty"), r#"<mi data-symbol="0">∞</mi>"#);
    assert_eq!(mathml("-"), r#"<mo data-symbol="0">−</mo>"#);
    assert_eq!(mathml(r"\int"), r#"<mo data-symbol="0">∫</mo>"#);
    assert_eq!(mathml(r"\{"), r#"<mo data-symbol="0">{</mo>"#);
    assert_eq!(
        mathml("a < b > c"),
        r#"<mi data-symbol="0">a</mi><mo data-symbol="1">&lt;</mo><mi data-symbol="2">b</mi><mo data-symbol="3">&gt;</mo><mi data-symbol="4">c</mi>"#
    );
}

#[test]
fn every_symbol_is_one_token() {
    for symbol in Symbol::all().filter(|s| s.latex() != r"\sqrt" && s.decorated_by().is_none()) {
        let out = mathml(symbol.latex());
        assert!(out.starts_with("<m"), "{symbol}");
        assert!(out.contains(r#"data-symbol="0""#), "{symbol}");
    }
}

#[test]
fn structures_number_symbols_in_reading_order() {
    assert_eq!(
        mathml(r"\frac { a + b } { 2 }"),
        r#"<mfrac data-symbol="0"><mrow><mi data-symbol="1">a</mi><mo data-symbol="2">+</mo><mi data-symbol="3">b</mi></mrow><mn data-symbol="4">2</mn></mfrac>"#
    );
    assert_eq!(
        mathml(r"\sqrt { x y }"),
        r#"<msqrt data-symbol="0"><mi data-symbol="1">x</mi><mi data-symbol="2">y</mi></msqrt>"#
    );
    // Index before radicand in reading order, after it in MathML.
    assert_eq!(
        mathml(r"\sqrt [ 3 ] { x }"),
        r#"<mroot data-symbol="0"><mi data-symbol="2">x</mi><mn data-symbol="1">3</mn></mroot>"#
    );
    assert_eq!(
        mathml(r"x _ { i } ^ { 2 }"),
        r#"<msubsup><mi data-symbol="0">x</mi><mi data-symbol="1">i</mi><mn data-symbol="2">2</mn></msubsup>"#
    );
    assert_eq!(
        mathml(r"\sum _ { i = 1 } ^ { n } i"),
        r#"<munderover><mo data-symbol="0">∑</mo><mrow><mi data-symbol="1">i</mi><mo data-symbol="2">=</mo><mn data-symbol="3">1</mn></mrow><mi data-symbol="4">n</mi></munderover><mi data-symbol="5">i</mi>"#
    );
    assert_eq!(
        mathml(r"\lim _ { x \to 0 }"),
        r#"<munder><mi data-symbol="0">lim</mi><mrow><mi data-symbol="1">x</mi><mo data-symbol="2">→</mo><mn data-symbol="3">0</mn></mrow></munder>"#
    );
    assert_eq!(
        mathml(r"\int _ { 0 } ^ { 1 }"),
        r#"<msubsup><mo data-symbol="0">∫</mo><mn data-symbol="1">0</mn><mn data-symbol="2">1</mn></msubsup>"#
    );
    assert_eq!(
        mathml(r"\prod ^ { n }"),
        r#"<mover><mo data-symbol="0">∏</mo><mi data-symbol="1">n</mi></mover>"#
    );
    assert_eq!(
        mathml(r"\sqrt { x } ^ { 2 }"),
        r#"<msup><msqrt data-symbol="0"><mi data-symbol="1">x</mi></msqrt><mn data-symbol="2">2</mn></msup>"#
    );
    assert_eq!(
        mathml(r"a _ { \frac { 1 } { 2 } }"),
        r#"<msub><mi data-symbol="0">a</mi><mfrac data-symbol="1"><mn data-symbol="2">1</mn><mn data-symbol="3">2</mn></mfrac></msub>"#
    );
}

#[test]
fn data_symbol_matches_graph_labels() {
    let latex = r"\frac { \sqrt [ n ] { x _ { 1 } ^ { 2 } } } { \sum _ { k } ^ { m } y '' } = \lim _ { t \to \infty } f";
    let graph = LabelGraph::from_latex(latex).unwrap();
    let out = graph.mathml().unwrap();
    let mut seen = vec![false; graph.symbols.len()];
    for part in out.split("data-symbol=\"").skip(1) {
        let index: usize = part[..part.find('"').unwrap()].parse().unwrap();
        assert!(!std::mem::replace(&mut seen[index], true));
    }
    assert!(seen.iter().all(|s| *s));
}

#[test]
fn canonical_form() {
    let graph = LabelGraph::from_latex(r"\int _ { 0 } ^ { 1 } x").unwrap();
    assert!(graph.is_canonical().unwrap());
    // Limits written as Above and Below: valid, same layout, not canonical.
    let mut limits = graph.clone();
    for edge in &mut limits.edges {
        edge.relation = match edge.relation {
            Relation::Sub => Relation::Below,
            Relation::Sup => Relation::Above,
            other => other,
        };
    }
    assert!(!limits.is_canonical().unwrap());
    assert_eq!(limits.mathml(), graph.mathml());
    // Symbols out of reading order.
    let mut swapped = LabelGraph::from_latex("a + b").unwrap();
    swapped.symbols.swap(0, 2);
    for edge in &mut swapped.edges {
        for end in [&mut edge.parent, &mut edge.child] {
            *end = match *end {
                0 => 2,
                2 => 0,
                other => other,
            };
        }
    }
    assert_eq!(swapped.canonical_latex().unwrap(), "a + b");
    assert!(!swapped.is_canonical().unwrap());
}

#[test]
fn decorations_wrap_their_group() {
    assert_eq!(
        mathml(r"\vec { u }"),
        r#"<mover accent="true"><mi data-symbol="1">u</mi><mo data-symbol="0">→</mo></mover>"#
    );
    assert_eq!(
        mathml(r"\overrightarrow { A B } _ { 1 }"),
        r#"<msub><mover accent="true"><mrow><mi data-symbol="1">A</mi><mi data-symbol="2">B</mi></mrow><mo data-symbol="0">→</mo></mover><mn data-symbol="3">1</mn></msub>"#
    );
    assert_eq!(
        mathml(r"\underline { x }"),
        r#"<munder accentunder="true"><mi data-symbol="1">x</mi><mo data-symbol="0">_</mo></munder>"#
    );
    assert_eq!(mathml(r"\partial"), r#"<mi data-symbol="0">∂</mi>"#);
    assert_eq!(mathml(r"\forall"), r#"<mo data-symbol="0">∀</mo>"#);
    assert_eq!(mathml(r"\Gamma"), r#"<mi data-symbol="0">Γ</mi>"#);
}
