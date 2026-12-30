use inkcommons_recognizer::math::{
    MathAnnotation, MathRegion, MathRelation, MathTruth, MathTruthSymbol, Relation,
};
use inkcommons_recognizer::stroke_graph::{
    context_features, pair_features, region_scale, CONTEXT_FEATURES, PAIR_FEATURES,
};
use inkcommons_recognizer::{Ink, InkRange, Point, Stroke};
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command;

fn stroke(points: &[(f32, f32)]) -> Stroke {
    Stroke {
        points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
    }
}

fn floats(bytes: Vec<u8>) -> Vec<f32> {
    bytes
        .chunks(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect()
}

/// Two lines. "x ^ 2" with strokes 0 to 2. Then "y _ 3" where the 3
/// (stroke 3) is written before the y (stroke 4), so the pair reads child
/// first.
#[test]
fn pairs_and_symbols_are_labelled_from_the_truth() {
    let ink = Ink {
        strokes: vec![
            stroke(&[(0., 0.), (1., 1.)]),
            stroke(&[(1., 0.), (0., 1.)]),
            stroke(&[(1.2, -0.5), (1.5, -0.5), (1.2, -0.1), (1.5, -0.1)]),
            stroke(&[(1.2, 3.5), (1.5, 3.7), (1.2, 4.)]),
            stroke(&[(0., 2.), (0.5, 3.), (1., 2.), (0.2, 4.)]),
        ],
    };
    let symbol = |label: &str, local: &[(u32, u32)]| MathTruthSymbol {
        label: label.into(),
        ink: local
            .iter()
            .map(|&(stroke, doc)| InkRange {
                stroke,
                start: 0,
                end: ink.strokes[doc as usize].points.len() as u32,
            })
            .collect(),
    };
    let annotation = MathAnnotation {
        regions: vec![
            MathRegion {
                strokes: vec![0, 1, 2],
                truth: Some(MathTruth {
                    symbols: vec![symbol("x", &[(0, 0), (1, 1)]), symbol("2", &[(2, 2)])],
                    relations: vec![MathRelation {
                        parent: 0,
                        child: 1,
                        relation: Relation::Sup,
                    }],
                    latex: "x ^ { 2 }".into(),
                }),
                result: None,
            },
            MathRegion {
                strokes: vec![3, 4],
                truth: Some(MathTruth {
                    symbols: vec![symbol("y", &[(1, 4)]), symbol("3", &[(0, 3)])],
                    relations: vec![MathRelation {
                        parent: 0,
                        child: 1,
                        relation: Relation::Sub,
                    }],
                    latex: "y _ { 3 }".into(),
                }),
                result: None,
            },
        ],
    };
    let xml = inkcommons_inkml::math::write(&ink, &annotation, &[]).unwrap();
    let base = Path::new("../../data/generated");
    fs::create_dir_all(base).unwrap();
    let dir = base.join(format!("test-math-pairs-{}", std::process::id()));
    fs::create_dir_all(dir.join("corpus/test/00000")).unwrap();
    fs::write(
        dir.join("corpus/manifest.json"),
        r#"{"version": 1, "kind": "math", "engine_commit": "e", "grammar": "g"}"#,
    )
    .unwrap();
    fs::write(dir.join("corpus/test/00000/00000004.inkml"), xml).unwrap();
    fs::write(
        dir.join("corpus/test/index.jsonl"),
        "{\"id\": 4, \"path\": \"test/00000/00000004.inkml\"}\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_inkrec"))
        .arg("math-pairs")
        .arg(dir.join("corpus"))
        .arg(dir.join("out"))
        .output()
        .unwrap();
    let read = |name: &str| fs::read(dir.join("out").join(name));
    let files = [
        read("test.pairs.tsv"),
        read("test.pairs.f32"),
        read("test.context.tsv"),
        read("test.context.f32"),
        read("manifest.json"),
    ];
    fs::remove_dir_all(&dir).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let [pair_rows, pair_values, symbol_rows, symbol_values, manifest] = files.map(Result::unwrap);
    assert_eq!(
        String::from_utf8(pair_rows).unwrap(),
        "merge\t4\t0\t0\t1\nSup\t4\t0\t0\t2\nSup\t4\t0\t1\t2\n-Sub\t4\t1\t0\t1\n"
    );
    let pair_values = floats(pair_values);
    assert_eq!(pair_values.len(), 4 * PAIR_FEATURES);
    let first = [0, 1, 2];
    let scale = region_scale(&ink, &first).unwrap();
    assert_eq!(
        pair_values[PAIR_FEATURES..2 * PAIR_FEATURES],
        pair_features(&ink, &first, 0, 2, scale).unwrap()
    );
    assert_eq!(
        String::from_utf8(symbol_rows).unwrap(),
        "x\t4\t0\t0\n2\t4\t0\t1\ny\t4\t1\t0\n3\t4\t1\t1\n"
    );
    let symbol_values = floats(symbol_values);
    assert_eq!(symbol_values.len(), 4 * CONTEXT_FEATURES);
    let second = [3, 4];
    let scale = region_scale(&ink, &second).unwrap();
    assert_eq!(
        symbol_values[2 * CONTEXT_FEATURES..3 * CONTEXT_FEATURES],
        context_features(&ink, &second, &[1], scale).unwrap()
    );
    let m: Value = serde_json::from_slice(&manifest).unwrap();
    assert_eq!(
        m["counts"]["test"],
        serde_json::json!({"pairs": 4, "symbols": 4})
    );
    assert_eq!(m["pair_counts"]["Sup"], serde_json::json!([0, 0, 2]));
    assert_eq!(
        m["coverage"]["test"],
        serde_json::json!({"multi_stroke_symbols": 1, "connected": 1, "relations": 2, "linked": 2,
                           "missed": {}})
    );
    assert_eq!(m["pair_labels"].as_array().unwrap().len(), 14);
    // The corpus manifest names neither a dataset nor inksynth: the
    // provenance of its split is unknown, which training refuses.
    assert_eq!(m["dataset_sources"], serde_json::json!({"test": null}));
}
