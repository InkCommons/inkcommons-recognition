//! Regenerate the deterministic, synthetic fixtures: three InkML lines and
//! the maths layouts that the Julia LaTeX and MathML writers must reproduce.
use inkcommons_cursive::{export_inkml, layout_french_hand, FrenchHand, FrenchStyle};
use inkcommons_math::{LabelGraph, Symbol};
use serde_json::{json, Value};
use std::path::Path;

/// Formulas covering every structure of the layout tree. Every vocabulary
/// symbol is added on its own (decorations over `x`).
const LAYOUTS: &[&str] = &[
    r"x ^ { 2 } + 1",
    r"x _ { i } ^ { 2 } - y _ { i j }",
    r"\frac { a + b } { 2 } \geq \sqrt { a b }",
    r"\frac { \frac { 1 } { x } } { 1 - \frac { 1 } { y } }",
    r"\sqrt [ 3 ] { x ^ { 2 } + 1 } \approx a _ { n + 1 }",
    r"\sqrt [ n ] { x } ^ { 2 } \sqrt { y } _ { 0 }",
    r"\sum _ { i = 1 } ^ { n } i = \frac { n ( n + 1 ) } { 2 }",
    r"\prod _ { k } a _ { k } \prod ^ { m } b",
    r"\int _ { 0 } ^ { 1 } f ( x ) d x",
    r"\int ^ { \infty } e ^ { - t } d t",
    r"\lim _ { x \to 0 } \frac { \sin x } { x } = 1",
    r"\{ x , y \} | y | < 2 , z > 0 .",
    r"f ' ( x ) \neq \cos ( \pi \cdot x ) \times \log y \div \ln z / \exp w !",
    r"\sqrt { \sum _ { i } ^ { n } x _ { i } ^ { 2 } } \leq [ \alpha \pm \beta ]",
    // Vocabulary v2 (ADR 0039): decorations, one arrow with two spellings.
    r"\vec { u } + \overrightarrow { A B } = \vec { e } _ { x }",
    r"\lVert \vec { u } \rVert ^ { 2 } = \vec { u } \cdot \vec { u }",
    r"\overline { z + 1 } = \overline { z } + 1 , \underline { x } ^ { 2 }",
    r"\overleftarrow { B A } \perp \vec { \imath } \wedge \vec { \jmath }",
    r"\forall \epsilon > 0 , \exists \delta > 0 : x \in E \Rightarrow f ( x ) \notin F",
    r"\iint _ { D } \frac { \partial f } { \partial x } d x d y",
    // Amendment 1: number sets with scripts, ℓ, the asterisk and arg.
    r"\forall x \in \mathbb{R} _ { + } ^ { * } , \exists n \in \mathbb{N} , \arg ( z ) = \ell * x",
];

fn layout(latex: &str) -> Value {
    let graph = LabelGraph::from_latex(latex).unwrap_or_else(|e| panic!("{latex}: {e}"));
    json!({
        "latex": graph.canonical_latex().expect("valid layout"),
        "symbols": graph.symbols.iter().map(|s| s.symbol.latex()).collect::<Vec<_>>(),
        "relations": graph.edges.iter().map(|e| json!({
            "parent": e.parent, "child": e.child, "relation": e.relation.name(),
        })).collect::<Vec<_>>(),
        "mathml": graph.mathml().expect("valid layout"),
    })
}

fn main() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../eval/fixtures");
    std::fs::create_dir_all(&out).expect("create eval/fixtures");
    for (text, hand, language, slug) in [
        ("bonjour", FrenchHand::Ecole, "fr", "bonjour"),
        ("été", FrenchHand::Connected, "fr", "ete"),
        ("Hello world", FrenchHand::Everyday, "en", "hello-world"),
    ] {
        let seed = 7;
        let points = layout_french_hand(text, seed, &hand.pen(), &FrenchStyle::default(), hand)
            .unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let document = export_inkml(text, &points, hand.name(), seed, language)
            .expect("valid synthetic profile");
        let path = out.join(format!("{}-{slug}.inkml", hand.name()));
        std::fs::write(&path, document).expect("write fixture");
        println!("{}", path.display());
    }
    let layouts: Vec<Value> =
        LAYOUTS
            .iter()
            .copied()
            .map(layout)
            .chain(Symbol::all().filter(|s| s.latex() != r"\sqrt").map(
                |s| match s.decorated_by() {
                    Some(_) => layout(&format!("{} {{ x }}", s.latex())),
                    None => layout(s.latex()),
                },
            ))
            .collect();
    let path = out.join("math-layouts.json");
    // One layout per line keeps diffs readable.
    let lines: Vec<String> = layouts.iter().map(Value::to_string).collect();
    let text = format!("[\n  {}\n]\n", lines.join(",\n  "));
    std::fs::write(&path, text).expect("write fixture");
    println!("{}", path.display());
}
