use inkcommons_recognizer::math::{
    MathAnnotation, MathRegion, MathRelation, MathTruth, MathTruthSymbol, Relation,
};
use inkcommons_recognizer::symbol::{symbol_features, SYMBOL_FEATURES};
use inkcommons_recognizer::{Ink, InkRange, Point, Stroke};
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command;

fn stroke(points: &[(f32, f32)]) -> Stroke {
    Stroke {
        points: points
            .iter()
            .map(|&(x, y)| Point {
                x,
                y,
                t: None,
                pressure: None,
            })
            .collect(),
    }
}

fn range(stroke: u32, ink: &Ink) -> InkRange {
    InkRange {
        stroke,
        start: 0,
        end: ink.strokes[stroke as usize].points.len() as u32,
    }
}

/// A page of two lines: "x ^ 2" written with strokes 0 to 2, then "1"
/// with stroke 3. The region of the second line lists stroke 3 only, so its
/// truth names it as region stroke 0.
#[test]
fn symbols_are_extracted_with_document_strokes() {
    let ink = Ink {
        strokes: vec![
            stroke(&[(0., 0.), (1., 1.)]),
            stroke(&[(1., 0.), (0., 1.)]),
            stroke(&[(1.2, -0.5), (1.5, -0.5), (1.2, -0.1), (1.5, -0.1)]),
            stroke(&[(0., 2.), (0., 3.)]),
        ],
    };
    let symbol = |label: &str, strokes: &[u32], local: &[u32]| MathTruthSymbol {
        label: label.into(),
        ink: strokes
            .iter()
            .zip(local)
            .map(|(&s, &l)| InkRange {
                stroke: l,
                ..range(s, &ink)
            })
            .collect(),
    };
    let annotation = MathAnnotation {
        regions: vec![
            MathRegion {
                strokes: vec![0, 1, 2],
                truth: Some(MathTruth {
                    symbols: vec![symbol("x", &[0, 1], &[0, 1]), symbol("2", &[2], &[2])],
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
                strokes: vec![3],
                truth: Some(MathTruth {
                    symbols: vec![symbol("1", &[3], &[0])],
                    relations: vec![],
                    latex: "1".into(),
                }),
                result: None,
            },
        ],
    };
    let xml = inkcommons_inkml::math::write(&ink, &annotation, &[]).unwrap();
    let base = Path::new("../../data/generated");
    fs::create_dir_all(base).unwrap();
    let dir = base.join(format!("test-math-symbols-{}", std::process::id()));
    fs::create_dir_all(dir.join("corpus/train/00000")).unwrap();
    fs::write(
        dir.join("corpus/manifest.json"),
        r#"{"version": 1, "kind": "math", "engine_commit": "e", "grammar": "g"}"#,
    )
    .unwrap();
    fs::write(dir.join("corpus/train/00000/00000007.inkml"), xml).unwrap();
    fs::write(
        dir.join("corpus/train/index.jsonl"),
        "{\"id\": 7, \"path\": \"train/00000/00000007.inkml\"}\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_inkrec"))
        .arg("math-symbols")
        .arg(dir.join("corpus"))
        .arg(dir.join("out"))
        .output()
        .unwrap();
    let read = |name: &str| fs::read(dir.join("out").join(name));
    let (rows, values, manifest) = (read("train.tsv"), read("train.f32"), read("manifest.json"));
    fs::remove_dir_all(&dir).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(rows.unwrap()).unwrap(),
        "x\t7\t0\t0\n2\t7\t0\t1\n1\t7\t1\t0\n"
    );
    let values: Vec<f32> = values
        .unwrap()
        .chunks(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    assert_eq!(values.len(), 3 * SYMBOL_FEATURES);
    assert_eq!(
        values[..SYMBOL_FEATURES],
        symbol_features(&ink, &[0, 1]).unwrap()
    );
    assert_eq!(
        values[2 * SYMBOL_FEATURES..],
        symbol_features(&ink, &[3]).unwrap()
    );
    let manifest: Value = serde_json::from_slice(&manifest.unwrap()).unwrap();
    assert_eq!(manifest["counts"]["train"], 3);
    assert_eq!(manifest["values"], SYMBOL_FEATURES);
    assert_eq!(manifest["class_counts"]["x"], serde_json::json!([1, 0, 0]));
    // The corpus manifest declares vocabulary v1: its classes are v1's.
    assert_eq!(manifest["vocabulary"], "inkcommons-math/1");
    assert_eq!(manifest["classes"].as_array().unwrap().len(), 118);
}
