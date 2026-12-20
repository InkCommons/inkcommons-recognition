use inkcommons_math::latex::{self, ParseError};
use inkcommons_math::{
    lg, Edge, GraphError, GraphSymbol, LabelGraph, Relation, Symbol, SymbolClass, Version,
    VOCABULARY,
};

fn sym(token: &str) -> Symbol {
    Symbol::from_latex(token).unwrap_or_else(|| panic!("{token} is in the vocabulary"))
}

fn norm(source: &str) -> String {
    latex::normalize(source).unwrap_or_else(|e| panic!("{source}: {e}"))
}

const FORMULAS: &[&str] = &[
    "x",
    "x ^ { 2 } + 2 x + 1 = 0",
    r"\frac { a + b } { 2 } \geq \sqrt { a b }",
    r"\sqrt [ 3 ] { x ^ { 2 } + 1 }",
    r"\sum _ { i = 1 } ^ { n } i = \frac { n ( n + 1 ) } { 2 }",
    r"\prod _ { k = 1 } ^ { n } k = n !",
    r"\int _ { 0 } ^ { 1 } f ( x ) d x",
    r"\lim _ { x \to 0 } \frac { \sin x } { x } = 1",
    r"e ^ { i \pi } + 1 = 0",
    r"a _ { n + 1 } = a _ { n } + r",
    r"x _ { i } ^ { 2 }",
    r"\frac { \frac { 1 } { 2 } } { 3 }",
    r"| x - 1 | < \epsilon",
    r"\{ 1 , 2 , 3 \}",
    r"f ' ( x ) = 2 x \cdot \ln 2",
    r"\sqrt { x } ^ { 2 } = x",
    r"( a + b ) ^ { 2 } = a ^ { 2 } + 2 a b + b ^ { 2 }",
    r"\Delta = b ^ { 2 } - 4 a c",
];

#[test]
fn vocabulary_is_complete_and_unique() {
    assert_eq!(VOCABULARY.len(), 182);
    assert_eq!(Version::V1.len(), 118);
    assert_eq!(Version::V2.len(), 182);
    assert_eq!(Version::CURRENT, Version::V2);
    for (i, a) in VOCABULARY.iter().enumerate() {
        for b in &VOCABULARY[i + 1..] {
            assert_ne!(a.latex, b.latex);
        }
    }
    let count = |v: Version, class| v.symbols().filter(|s| s.class() == class).count();
    assert_eq!(count(Version::V1, SymbolClass::Digit), 10);
    assert_eq!(count(Version::V1, SymbolClass::Latin), 52);
    assert_eq!(count(Version::V1, SymbolClass::Greek), 18);
    assert_eq!(count(Version::V1, SymbolClass::Function), 6);
    // v2: 64 new symbols (ADR 0039: 55, then 9 by amendment 1).
    assert_eq!(count(Version::V2, SymbolClass::Latin), 55);
    assert_eq!(count(Version::V2, SymbolClass::Greek), 38);
    assert_eq!(count(Version::V2, SymbolClass::Function), 10);
    assert_eq!(count(Version::V2, SymbolClass::Set), 6);
    assert_eq!(count(Version::V2, SymbolClass::Decoration), 4);
    assert_eq!(count(Version::V2, SymbolClass::Logic), 4);
    for v in Version::ALL {
        assert_eq!(Version::from_name(v.name()), Some(v));
        assert_eq!(Version::from_len(v.len()), Some(v));
    }
    assert_eq!(Version::of(sym("x")), Version::V1);
    assert_eq!(Version::of(sym(r"\forall")), Version::V2);
}

#[test]
fn every_symbol_round_trips() {
    for symbol in Symbol::all() {
        assert_eq!(Symbol::from_latex(symbol.latex()), Some(symbol));
        assert_eq!(Symbol::from_index(symbol.index()), Some(symbol));
        assert_eq!(Symbol::from_lg_label(symbol.lg_label()), Some(symbol));
        // Each symbol alone (the root sign and decorations need an argument).
        let source = if symbol.latex() == r"\sqrt" {
            format!("{} {{ x }}", symbol.latex())
        } else if symbol.decorated_by().is_some() {
            format!("{} {{ x y }}", symbol.latex())
        } else {
            symbol.latex().to_string()
        };
        assert_eq!(norm(&source), source, "{symbol}");
        let graph = LabelGraph::from_latex(&source).unwrap();
        assert_eq!(graph.canonical_latex().unwrap(), source);
    }
}

#[test]
fn canonical_formulas_are_fixed_points() {
    for &formula in FORMULAS {
        assert_eq!(norm(formula), formula);
        let graph = LabelGraph::from_latex(formula).unwrap();
        assert_eq!(graph.validate().unwrap(), 0);
        assert_eq!(graph.canonical_latex().unwrap(), formula);
        let tree = latex::parse(formula).unwrap();
        assert_eq!(
            graph.to_tree().unwrap().without_spans(),
            tree.without_spans()
        );
        assert_eq!(graph.symbols.len(), tree.symbol_count());
        assert_eq!(graph.edges.len(), graph.symbols.len() - 1);
    }
}

#[test]
fn spellings_normalize_to_one_form() {
    let cases = [
        (r"x^2+1", "x ^ { 2 } + 1"),
        (r"x^{2}+1", "x ^ { 2 } + 1"),
        (r"{x}^{2}+{1}", "x ^ { 2 } + 1"),
        (r"x^2_i", "x _ { i } ^ { 2 }"),
        (r"\dfrac12", r"\frac { 1 } { 2 }"),
        (r"\tfrac{1}{2}", r"\frac { 1 } { 2 }"),
        (r"\left( \frac{a}{b} \right)", r"( \frac { a } { b } )"),
        (r"\left. x \right|", r"x |"),
        (r"a \le b \ge c \ne d", r"a \leq b \geq c \neq d"),
        (r"x \rightarrow \infty", r"x \to \infty"),
        (r"\lbrace x \rbrace", r"\{ x \}"),
        (r"\varepsilon \varphi", r"\epsilon \phi"),
        // v2: primes are ordinary symbols after their base, as written.
        (r"f^\prime", r"f '"),
        // The formula editor's double prime, braced or not, and its character.
        (r"f^{\doubleprime}(x)", r"f ' ' ( x )"),
        (r"f^\doubleprime (x)", r"f ' ' ( x )"),
        (r"f^{\prime\prime\prime}", r"f ' ' '"),
        (r"f_1^{\prime}(x)", r"f _ { 1 } ' ( x )"),
        (r"f'^2", r"f ' ^ { 2 }"),
        ("f″", "f ' '"),
        (r"y\doubleprime+y=0", "y ' ' + y = 0"),
        (
            r"\displaystyle \sum\limits_{i=1}^n",
            r"\sum _ { i = 1 } ^ { n }",
        ),
        (r"a\,b\;c\quad d~e", "a b c d e"),
        (r"\sqrt2", r"\sqrt { 2 }"),
        (r"x^\alpha", r"x ^ { \alpha }"),
        (r"2^\frac12", r"2 ^ { \frac { 1 } { 2 } }"),
        ("α + β ≤ π", r"\alpha + \beta \leq \pi"),
        ("x − 1 ≠ 0", r"x - 1 \neq 0"),
        ("√x · ∞ → ∑", r"\sqrt { x } \cdot \infty \to \sum"),
        (r"\sqrt[{]}]{x}", r"\sqrt [ { ] } ] { x }"),
        // Spellings of the formula editor's on-screen maths keyboard.
        (r"\int_0^1 x\,\mathrm{d}x", r"\int _ { 0 } ^ { 1 } x d x"),
        (r"\mathrm d t", "d t"),
        (
            r"\operatorname{sin} x + \mathrm{ln}(x)",
            r"\sin x + \ln ( x )",
        ),
        (r"\mathrm{\Delta} x", r"\Delta x"),
        (r"\exponentialE^{\imaginaryI\pi}", r"e ^ { i \pi }"),
        (r"\differentialD x", "d x"),
        (r"\left\lvert x\right\rvert", "| x |"),
        (r"x \longrightarrow 0", r"x \to 0"),
        (r"a \leqslant b \geqslant c", r"a \leq b \geq c"),
        (r"a \cdotp b \centerdot c", r"a \cdot b \cdot c"),
        (r#"\char"0391 + \char"03A1 + \char913"#, "A + P + A"),
        (r#"\char"03B1"#, r"\alpha"),
        (r"\Kappa \Alpha \Rho \Chi \omicron", "K A P X o"),
        ("Α Β Ε Ζ Η Ι Κ Μ Ν Ο Ρ Τ Χ ο", "A B E Z H I K M N O P T X o"),
    ];
    for (input, expected) in cases {
        assert_eq!(norm(input), expected, "{input}");
        assert_eq!(norm(expected), expected, "{expected} is canonical");
    }
}

#[test]
fn spans_point_at_source_tokens() {
    let source = r"\frac{a}{\beta}";
    let graph = LabelGraph::from_latex(source).unwrap();
    let texts: Vec<&str> = graph
        .symbols
        .iter()
        .map(|s| &source[s.source.clone().unwrap()])
        .collect();
    assert_eq!(texts, [r"\frac", "a", r"\beta"]);
    assert_eq!(graph.symbols[0].symbol, sym("-"));
}

#[test]
fn relations_follow_the_layout() {
    let graph =
        LabelGraph::from_latex(r"\sum_{i}^{n} x_j^2 \frac{a}{b} \sqrt[3]{y} \int_0^1").unwrap();
    let labels: Vec<&str> = graph.symbols.iter().map(|s| s.symbol.latex()).collect();
    assert_eq!(
        labels,
        [r"\sum", "i", "n", "x", "j", "2", "-", "a", "b", r"\sqrt", "3", "y", r"\int", "0", "1"]
    );
    let edges: Vec<(usize, usize, Relation)> = graph
        .edges
        .iter()
        .map(|e| (e.parent, e.child, e.relation))
        .collect();
    use Relation::*;
    assert_eq!(
        edges,
        [
            (0, 1, Below),
            (0, 2, Above),
            (3, 4, Sub),
            (3, 5, Sup),
            (0, 3, Right),
            (6, 7, Above),
            (6, 8, Below),
            (3, 6, Right),
            (9, 10, Above),
            (9, 11, Inside),
            (6, 9, Right),
            (12, 13, Sub),
            (12, 14, Sup),
            (9, 12, Right),
        ]
    );
}

#[test]
fn alternative_limit_placements_map_to_canonical_trees() {
    use Relation::*;
    let symbols = |labels: &[&str]| {
        labels
            .iter()
            .map(|l| GraphSymbol {
                symbol: sym(l),
                strokes: Vec::new(),
                source: None,
            })
            .collect::<Vec<_>>()
    };
    let edge = |parent, child, relation| Edge {
        parent,
        child,
        relation,
    };
    // Inline sum limits written at the corners.
    let graph = LabelGraph {
        symbols: symbols(&[r"\sum", "i", "n"]),
        edges: vec![edge(0, 1, Sub), edge(0, 2, Sup)],
    };
    assert_eq!(graph.canonical_latex().unwrap(), r"\sum _ { i } ^ { n }");
    assert_eq!(
        graph.normalized().unwrap(),
        LabelGraph::from_latex(r"\sum_i^n")
            .unwrap()
            .without_sources()
    );
    // Display integral limits written above and below.
    let graph = LabelGraph {
        symbols: symbols(&[r"\int", "0", "1"]),
        edges: vec![edge(0, 2, Above), edge(0, 1, Below)],
    };
    assert_eq!(graph.canonical_latex().unwrap(), r"\int _ { 0 } ^ { 1 }");
}

trait WithoutSources {
    fn without_sources(self) -> LabelGraph;
}

impl WithoutSources for LabelGraph {
    fn without_sources(mut self) -> LabelGraph {
        for symbol in &mut self.symbols {
            symbol.source = None;
        }
        self
    }
}

#[test]
fn normalized_keeps_strokes_with_their_symbols() {
    use Relation::*;
    // x^2 + 1 with the symbols listed in writing order 2, +, x, 1.
    let graph = LabelGraph {
        symbols: vec![
            GraphSymbol {
                symbol: sym("2"),
                strokes: vec![1],
                source: None,
            },
            GraphSymbol {
                symbol: sym("+"),
                strokes: vec![2, 3],
                source: None,
            },
            GraphSymbol {
                symbol: sym("x"),
                strokes: vec![0],
                source: None,
            },
            GraphSymbol {
                symbol: sym("1"),
                strokes: vec![4],
                source: None,
            },
        ],
        edges: vec![
            Edge {
                parent: 2,
                child: 0,
                relation: Sup,
            },
            Edge {
                parent: 2,
                child: 1,
                relation: Right,
            },
            Edge {
                parent: 1,
                child: 3,
                relation: Right,
            },
        ],
    };
    assert_eq!(graph.validate().unwrap(), 2);
    let normal = graph.normalized().unwrap();
    let pairs: Vec<(&str, Vec<u32>)> = normal
        .symbols
        .iter()
        .map(|s| (s.symbol.latex(), s.strokes.clone()))
        .collect();
    assert_eq!(
        pairs,
        [
            ("x", vec![0]),
            ("2", vec![1]),
            ("+", vec![2, 3]),
            ("1", vec![4])
        ]
    );
    assert_eq!(normal.canonical_latex().unwrap(), "x ^ { 2 } + 1");
}

#[test]
fn lg_round_trips() {
    let mut graph = LabelGraph::from_latex(r"\frac{1}{x}, y")
        .unwrap()
        .without_sources();
    for (i, symbol) in graph.symbols.iter_mut().enumerate() {
        symbol.strokes = vec![2 * i as u32, 2 * i as u32 + 1];
    }
    let text = lg::write(&graph);
    assert!(text.contains("O, s3, COMMA, 1.0, 6, 7\n"), "{text}");
    assert!(text.contains("R, s0, s1, Above, 1.0\n"), "{text}");
    assert_eq!(lg::read(&text).unwrap(), graph);
}

#[test]
fn lg_reads_other_writers() {
    let text =
        "# from another tool\n\nO, x_1, x, 1.0, 3, 4\nO,2_1,2,0.5,5\nEO, x_1, 2_1, Sup, 1.0\n";
    let graph = lg::read(text).unwrap();
    assert_eq!(graph.symbols[0].strokes, [3, 4]);
    assert_eq!(graph.canonical_latex().unwrap(), "x ^ { 2 }");
    assert!(matches!(
        lg::read("N, 1, x, 1.0"),
        Err(lg::LgError::UnsupportedLine { line: 1 })
    ));
    assert!(matches!(
        lg::read("O, a, \\nabla, 1.0, 1"),
        Err(lg::LgError::UnknownLabel { line: 1, .. })
    ));
    assert!(matches!(
        lg::read("O, a, x, 1.0, 1\nR, a, b, Sup, 1.0"),
        Err(lg::LgError::UnknownObject { line: 2, .. })
    ));
    assert!(matches!(
        lg::read("O, a, x, 1.0, 1\nO, b, y, 1.0, 2\nR, a, b, NoRel, 1.0"),
        Err(lg::LgError::UnknownRelation { line: 3, .. })
    ));
    assert!(matches!(
        lg::read("O, a, x, one, 1"),
        Err(lg::LgError::BadNumber { line: 1, .. })
    ));
    assert!(matches!(
        lg::read("O, a, x, 1.0, 1\nO, a, y, 1.0, 2"),
        Err(lg::LgError::DuplicateObject { line: 2, .. })
    ));
}

#[test]
fn invalid_latex_is_rejected_with_positions() {
    let cases: &[(&str, ParseError)] = &[
        ("", ParseError::Empty),
        ("  ", ParseError::Empty),
        (
            r"x \emptyset",
            ParseError::UnknownCommand {
                name: "emptyset".into(),
                at: 2,
            },
        ),
        (
            "x ∅ y",
            ParseError::UnsupportedCharacter {
                character: '∅',
                at: 2,
            },
        ),
        (
            r"a & b",
            ParseError::Unsupported {
                what: "an alignment tab",
                at: 2,
            },
        ),
        (
            r"a \\ b",
            ParseError::Unsupported {
                what: "a line break",
                at: 2,
            },
        ),
        (
            r"\begin{matrix}",
            ParseError::Unsupported {
                what: "an environment",
                at: 0,
            },
        ),
        ("x^{}", ParseError::EmptyGroup { at: 2 }),
        ("{x", ParseError::UnclosedGroup { at: 0 }),
        ("x}", ParseError::UnexpectedClose { at: 1 }),
        (r"\frac{1}", ParseError::MissingArgument { at: 0 }),
        ("^2", ParseError::ScriptWithoutBase { at: 0 }),
        ("x^2^3", ParseError::DuplicateScript { at: 3 }),
        (r"\vec", ParseError::MissingArgument { at: 0 }),
        (
            r"\not x",
            ParseError::UnknownCommand {
                name: "not".into(),
                at: 0,
            },
        ),
        (r"\frac12^2", ParseError::ScriptOnFraction { at: 7 }),
        (r"\left x", ParseError::BadDelimiter { at: 0 }),
        ("x^", ParseError::MissingArgument { at: 1 }),
    ];
    for (source, expected) in cases {
        assert_eq!(
            latex::parse(source).as_ref().err(),
            Some(expected),
            "{source}"
        );
        assert!(!expected.to_string().is_empty());
    }
    let deep = format!("{}x{}", "{".repeat(40), "}".repeat(40));
    assert!(matches!(
        latex::parse(&deep),
        Err(ParseError::TooDeep { .. })
    ));
}

#[test]
fn invalid_graphs_are_rejected() {
    use Relation::*;
    let graph = |labels: &[&str], edges: &[(usize, usize, Relation)]| LabelGraph {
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
    };
    let cases = [
        (graph(&[], &[]), GraphError::Empty),
        (
            graph(&["x"], &[(0, 1, Right)]),
            GraphError::EdgeOutOfRange { edge: 0 },
        ),
        (
            graph(&["x"], &[(0, 0, Right)]),
            GraphError::SelfLoop { symbol: 0 },
        ),
        (
            graph(&["x", "y", "z"], &[(0, 2, Right), (1, 2, Sup)]),
            GraphError::SecondParent { symbol: 2 },
        ),
        (
            graph(&["x", "y", "z"], &[(0, 1, Sup), (0, 2, Sup)]),
            GraphError::DuplicateRelation {
                symbol: 0,
                relation: Sup,
            },
        ),
        (
            graph(&["x", "y"], &[(0, 1, Right), (1, 0, Right)]),
            GraphError::NoRoot,
        ),
        (
            graph(&["x", "y"], &[]),
            GraphError::SeveralRoots {
                first: 0,
                second: 1,
            },
        ),
        (
            graph(&["x", "y", "z"], &[(1, 2, Right), (2, 1, Sup)]),
            GraphError::Unreachable { symbol: 1 },
        ),
        (
            graph(&["x", "y"], &[(0, 1, Above)]),
            GraphError::InvalidRelation {
                symbol: 0,
                relation: Above,
            },
        ),
        (
            graph(&["x", "y"], &[(0, 1, Inside)]),
            GraphError::InvalidRelation {
                symbol: 0,
                relation: Inside,
            },
        ),
        (
            graph(&["-", "y"], &[(0, 1, Above)]),
            GraphError::IncompleteFraction { symbol: 0 },
        ),
        (
            graph(&[r"\sqrt", "y"], &[(0, 1, Above)]),
            GraphError::MissingRadicand { symbol: 0 },
        ),
        (
            graph(&[r"\sum", "i", "j"], &[(0, 1, Sub), (0, 2, Below)]),
            GraphError::ConflictingScripts { symbol: 0 },
        ),
    ];
    for (g, expected) in cases {
        let error = g.to_tree().err();
        assert_eq!(error.as_ref(), Some(&expected), "{g:?}");
        assert!(!expected.to_string().is_empty());
    }

    let mut shared = LabelGraph::from_latex("x y").unwrap();
    shared.symbols[0].strokes = vec![0, 1];
    shared.symbols[1].strokes = vec![1];
    assert_eq!(
        shared.validate(),
        Err(GraphError::SharedStroke { stroke: 1 })
    );
    shared.symbols[1].strokes.clear();
    assert_eq!(
        shared.validate(),
        Err(GraphError::MissingStrokes { symbol: 1 })
    );
}

#[test]
fn minus_without_fraction_parts_is_a_minus() {
    let graph = LabelGraph::from_latex("a - b").unwrap();
    assert_eq!(graph.canonical_latex().unwrap(), "a - b");
}

#[test]
fn unknown_wrapped_words_are_rejected_not_spelled() {
    for (input, name) in [
        (r"\mathrm{abs}(x)", "mathrm{abs}"),
        (r"\operatorname{arcsinh} x", "operatorname{arcsinh}"),
        (r"\operatorname x", "operatorname"),
    ] {
        match inkcommons_math::latex::parse(input) {
            Err(inkcommons_math::latex::ParseError::UnknownCommand { name: got, at }) => {
                assert_eq!((got.as_str(), at), (name, 0), "{input}")
            }
            other => panic!("{input}: {other:?}"),
        }
    }
    assert!(inkcommons_math::latex::parse(r#"\char"2205"#).is_err());
}
