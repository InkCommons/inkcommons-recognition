//! Emit a seeded maths model, ink and native Rust answers for js/math-smoke.mjs.
use inkcommons_math::Symbol;
use inkcommons_recognizer::math_parse::Rescoring;
use inkcommons_recognizer::math_prior::LatexPrior;
use inkcommons_recognizer::page::{
    recognize_math_page, recognize_math_page_rescored, recognize_math_region,
    recognize_math_region_rescored, recognize_math_system, PageOptions,
};
use inkcommons_recognizer::stroke_graph::{pair_labels, CONTEXT_FEATURES, PAIR_FEATURES};
use inkcommons_recognizer::symbol_mlp::{StrokeModel, SymbolMlp, SYMBOL_MLP_ARCHITECTURE};
use inkcommons_recognizer::{Ink, Model, Point, Stroke};
use serde_json::json;

/// A two-layer symbol-mlp-v1 file with xorshift32 weights in [-0.5, 0.5).
fn model(seed: &mut u32, inputs: usize, classes: usize, kind: &str) -> Vec<u8> {
    let hidden = 8;
    let mut data = Vec::new();
    let mut header = json!({"__metadata__": {
        "architecture": SYMBOL_MLP_ARCHITECTURE, "activation": "relu", "layers": "2",
        "inputs": inputs.to_string(), "classes": classes.to_string(),
        "features": "inkcommons-stroke-graph", "features_version": "1", "kind": kind,
    }});
    for (layer, rows, cols) in [(0, hidden, inputs), (1, classes, hidden)] {
        for (name, len, shape) in [
            ("weight", rows * cols, vec![rows, cols]),
            ("bias", rows, vec![rows]),
        ] {
            let start = data.len();
            for _ in 0..len {
                *seed ^= *seed << 13;
                *seed ^= *seed >> 17;
                *seed ^= *seed << 5;
                data.extend(((*seed >> 24) as f32 / 256. - 0.5).to_le_bytes());
            }
            header[format!("{layer}.{name}")] =
                json!({"dtype": "F32", "shape": shape, "data_offsets": [start, data.len()]});
        }
    }
    let header = serde_json::to_vec(&header).unwrap();
    [(header.len() as u64).to_le_bytes().to_vec(), header, data].concat()
}

fn stroke(xy: &[[f32; 2]]) -> Stroke {
    Stroke {
        points: xy.iter().map(|&[x, y]| Point::new(x, y)).collect(),
    }
}

fn main() {
    let mut seed = 7u32;
    let labels = pair_labels();
    let pairs_alphabet: String = labels.iter().map(|l| format!("{l}\n")).collect();
    let context_alphabet: String = Symbol::all().map(|s| format!("{}\n", s.latex())).collect();
    let pairs = model(&mut seed, PAIR_FEATURES, labels.len(), "pairs");
    let context = model(
        &mut seed,
        CONTEXT_FEATURES,
        Symbol::all().count(),
        "context",
    );
    let stroke_model = StrokeModel::new(
        SymbolMlp::from_bytes(&pairs, pairs_alphabet.as_bytes()).unwrap(),
        SymbolMlp::from_bytes(&context, context_alphabet.as_bytes()).unwrap(),
    )
    .unwrap();
    let id = Model {
        id: "test/random".into(),
        version: "1".into(),
    };
    // x^2 + 1: a cross, a small 2 up right, a plus and a one.
    let region: Vec<Vec<[f32; 2]>> = vec![
        vec![[0., 0.], [5., 6.]],
        vec![[5., 0.], [0., 6.]],
        vec![[6., -4.], [8., -5.], [7., -2.], [9., -2.]],
        vec![[12., 3.], [17., 3.]],
        vec![[14.5, 0.5], [14.5, 5.5]],
        vec![[21., 0.], [21., 6.]],
    ];
    let ink = Ink {
        strokes: region.iter().map(|s| stroke(s)).collect(),
    };
    let all: Vec<u32> = (0..ink.strokes.len() as u32).collect();
    let read = |n| recognize_math_region(&stroke_model, &ink, &all, &id, n).unwrap();
    // Two words, then a stacked fraction, as in the page analysis tests.
    let body = |x: f32, y: f32| vec![[x, y], [x + 3., y + 10.], [x + 10., y + 8.]];
    let page: Vec<Vec<[f32; 2]>> = vec![
        body(0., 0.),
        body(13., 0.),
        body(45., 2.),
        vec![[40., 15.], [60., 15.]],
        body(45., 18.),
        body(70., 0.),
    ];
    let page_ink = Ink {
        strokes: page.iter().map(|s| stroke(s)).collect(),
    };
    let page_result =
        |n| recognize_math_page(&stroke_model, &page_ink, PageOptions::default(), &id, n).unwrap();
    // A tiny LaTeX prior, at a weight large enough to reorder the readings.
    let prior = LatexPrior::build(["x ^ { 2 } + 1", "x + 1 = 2", "\\frac { 1 } { 2 }"]);
    let prior_weight = 4f32;
    let rescoring = Rescoring {
        prior: &prior,
        weight: prior_weight,
    };
    let five_prior =
        recognize_math_region_rescored(&stroke_model, &ink, &all, &id, 5, Some(&rescoring))
            .unwrap();
    let page_prior = recognize_math_page_rescored(
        &stroke_model,
        &page_ink,
        PageOptions::default(),
        &id,
        5,
        Some(&rescoring),
    )
    .unwrap();
    // A sharp brace and two rows of bars (ADR 0050): the system reader's
    // reply, or one formula when the seeded model reads no equations.
    let mut braced: Vec<Vec<[f32; 2]>> = vec![vec![
        [15., 0.],
        [7., 10.],
        [7., 56.],
        [0., 75.],
        [7., 94.],
        [7., 140.],
        [15., 150.],
    ]];
    for y in [20., 95.] {
        for x in [24., 48., 72., 96.] {
            braced.push(vec![[x, y], [x, y + 30.]]);
        }
    }
    let braced_ink = Ink {
        strokes: braced.iter().map(|s| stroke(s)).collect(),
    };
    let braced_all: Vec<u32> = (0..braced_ink.strokes.len() as u32).collect();
    let braced_reply = match recognize_math_system(&stroke_model, &braced_ink, &id, None) {
        Some(system) => json!(system),
        None => {
            json!(recognize_math_region(&stroke_model, &braced_ink, &braced_all, &id, 5).unwrap())
        }
    };
    let page_one = page_result(1);
    assert_eq!(page_one.layout.math.len(), 1);
    println!(
        "{}",
        json!({
            "pairs": pairs, "pairsAlphabet": pairs_alphabet,
            "context": context, "contextAlphabet": context_alphabet,
            "model": id, "region": region, "one": read(1), "five": read(5),
            "page": page, "pageOne": page_one, "pageFive": page_result(5),
            "prior": prior.to_text(), "priorWeight": prior_weight,
            "fivePrior": five_prior, "pagePrior": page_prior,
            "braced": braced, "bracedReply": braced_reply,
        })
    );
}
