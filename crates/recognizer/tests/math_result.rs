#![cfg(feature = "serde")]

use inkcommons_recognizer::math::{
    MathAnnotation, MathRecognition, Relation, MATH_RESULT_VERSION, MATH_VOCABULARIES,
    MATH_VOCABULARY,
};
use inkcommons_recognizer::{Ink, InkRange, Point, Stroke};
use serde_json::Value;

const FINAL: &str = include_str!("../../../schema/examples/math-result.v1.json");
const PARTIAL: &str = include_str!("../../../schema/examples/math-result.v1.partial.json");
const ANNOTATION: &str = include_str!("../../../schema/examples/inkml-math-annotation.v1.json");

fn source(lengths: &[usize]) -> Ink {
    Ink {
        strokes: lengths
            .iter()
            .map(|&len| Stroke {
                points: vec![Point::new(0.0, 0.0); len],
            })
            .collect(),
    }
}

fn round_trip<T>(example: &str) -> T
where
    T: serde::de::DeserializeOwned + serde::Serialize + PartialEq + std::fmt::Debug,
{
    let value: T = serde_json::from_str(example).unwrap();
    let encoded = serde_json::to_string(&value).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&encoded).unwrap(),
        serde_json::from_str::<Value>(example).unwrap()
    );
    assert_eq!(serde_json::from_str::<T>(&encoded).unwrap(), value);
    value
}

/// Decode `example` after changing it with `edit`.
fn edited(example: &str, edit: impl FnOnce(&mut Value)) -> Result<MathRecognition, String> {
    let mut value: Value = serde_json::from_str(example).unwrap();
    edit(&mut value);
    serde_json::from_value(value).map_err(|e| e.to_string())
}

#[test]
fn specification_example() {
    let result: MathRecognition = round_trip(FINAL);
    assert_eq!(result.version, MATH_RESULT_VERSION);
    assert_eq!(result.vocabulary, MATH_VOCABULARY);
    assert!(!result.partial);
    let best = result.best().unwrap();
    assert_eq!(best.latex, "x ^ { 2 } + 1");
    assert_eq!(best.relations[0].relation, Relation::Sup);
    assert_eq!(
        best.unassigned,
        [InkRange {
            stroke: 5,
            start: 0,
            end: 1
        }]
    );
    result.validate_for(&source(&[14, 9, 4, 4, 5, 1])).unwrap();
    // A final result accounts for every point: a longer stroke fails.
    assert!(result.validate_for(&source(&[14, 9, 4, 4, 5, 2])).is_err());
    // Out of range.
    assert!(result.validate_for(&source(&[14, 9, 4, 4, 5])).is_err());
    assert!(result.validate_for(&source(&[13, 9, 4, 4, 5, 1])).is_err());
}

#[test]
fn partial_snapshot_shares_a_stroke_and_leaves_points_out() {
    let result: MathRecognition = round_trip(PARTIAL);
    assert!(result.partial);
    // Stroke 4 is not explained yet: allowed while partial.
    result.validate_for(&source(&[42, 8, 6, 11, 5])).unwrap();
    let mut final_result = result.clone();
    final_result.partial = false;
    assert!(final_result
        .validate_for(&source(&[42, 8, 6, 11, 5]))
        .is_err());
    final_result.validate_for(&source(&[42, 8, 6, 11])).unwrap();
}

#[test]
fn projections_must_match_the_graph() {
    let latex = |v: &mut Value| v["candidates"][0]["latex"] = "x^2+1".into();
    assert!(edited(FINAL, latex).unwrap_err().contains("latex"));
    let mathml = |v: &mut Value| {
        let m = v["candidates"][0]["mathml"]
            .as_str()
            .unwrap()
            .replace("mn", "mi");
        v["candidates"][0]["mathml"] = m.into();
    };
    assert!(edited(FINAL, mathml).unwrap_err().contains("mathml"));
}

#[test]
fn graph_rules() {
    // Not a tree.
    let cycle = |v: &mut Value| v["candidates"][0]["relations"][2]["child"] = 0.into();
    assert!(edited(FINAL, cycle).is_err());
    // Too few relations.
    let missing = |v: &mut Value| {
        v["candidates"][0]["relations"]
            .as_array_mut()
            .unwrap()
            .pop();
    };
    assert!(edited(FINAL, missing).is_err());
    // Unknown relation and label.
    let relation =
        |v: &mut Value| v["candidates"][0]["relations"][0]["relation"] = "Superscript".into();
    assert!(edited(FINAL, relation).is_err());
    let label = |v: &mut Value| v["candidates"][0]["symbols"][0]["label"] = "\\xi".into();
    assert!(edited(FINAL, label).is_err());
    // Valid layout, but not in canonical reading order.
    let order = |v: &mut Value| {
        let c = &mut v["candidates"][0];
        c["symbols"].as_array_mut().unwrap().swap(0, 1);
        c["relations"][0] = serde_json::json!({"parent": 1, "child": 0, "relation": "Sup"});
        c["relations"][1]["parent"] = 1.into();
    };
    assert!(edited(FINAL, order).unwrap_err().contains("canonical"));
}

#[test]
fn scores_and_alternatives() {
    let rising = |v: &mut Value| v["candidates"][1]["score"] = 0.9.into();
    assert!(edited(FINAL, rising).is_err());
    let above =
        |v: &mut Value| v["candidates"][0]["symbols"][0]["alternatives"][0]["score"] = 0.99.into();
    assert!(edited(FINAL, above).is_err());
    let same =
        |v: &mut Value| v["candidates"][0]["symbols"][0]["alternatives"][0]["label"] = "x".into();
    assert!(edited(FINAL, same).is_err());
    let outside = |v: &mut Value| v["candidates"][0]["symbols"][1]["score"] = 1.5.into();
    assert!(edited(FINAL, outside).is_err());
}

#[test]
fn ink_ranges_are_disjoint_and_non_empty() {
    let shared = |v: &mut Value| {
        v["candidates"][0]["unassigned"][0] = serde_json::json!({"stroke": 4, "start": 4, "end": 5})
    };
    assert!(edited(FINAL, shared).unwrap_err().contains("two symbols"));
    let overlap = |v: &mut Value| v["candidates"][0]["symbols"][3]["ink"][0]["stroke"] = 2.into();
    assert!(edited(FINAL, overlap).is_err());
    let empty = |v: &mut Value| v["candidates"][0]["symbols"][1]["ink"] = serde_json::json!([]);
    assert!(edited(FINAL, empty).is_err());
    let empty_range = |v: &mut Value| v["candidates"][0]["unassigned"][0]["end"] = 0.into();
    assert!(edited(FINAL, empty_range).is_err());
}

#[test]
fn envelope() {
    assert!(edited(FINAL, |v| v["kind"] = "text".into()).is_err());
    assert!(edited(FINAL, |v| v["version"] = 2.into()).is_err());
    assert!(edited(FINAL, |v| v["vocabulary"] = "inkcommons-math/3".into()).is_err());
    // A v1 result is also a valid v2 result (ADR 0039).
    assert!(edited(FINAL, |v| v["vocabulary"] = "inkcommons-math/2".into()).is_ok());
    // Labels must be in the declared vocabulary.
    let v2_label = |v: &mut Value| {
        v["candidates"][0]["symbols"][0]["alternatives"] =
            serde_json::json!([{"label": "\\forall", "score": 0.0}])
    };
    assert!(edited(FINAL, v2_label).is_err());
    assert!(edited(FINAL, |v| {
        v2_label(v);
        v["vocabulary"] = "inkcommons-math/2".into();
    })
    .is_ok());
    assert!(edited(FINAL, |v| v["extra"] = 1.into()).is_err());
    assert!(edited(FINAL, |v| v["candidates"][0]["unassigned"] = Value::Null).is_err());
    assert!(edited(FINAL, |v| v["model"]["id"] = " ".into()).is_err());
    let none = edited(FINAL, |v| v["candidates"] = serde_json::json!([])).unwrap();
    assert!(none.best().is_none());
}

#[test]
fn annotation() {
    let annotation: MathAnnotation = round_trip(ANNOTATION);
    assert_eq!(annotation.regions.len(), 2);
    assert!(annotation.regions[0].result.is_none());
    let mut lengths = vec![1; 11];
    lengths[3] = 14;
    lengths[4] = 9;
    lengths[7] = 20;
    lengths[8] = 6;
    lengths[9] = 6;
    lengths[10] = 15;
    annotation.validate_for(&source(&lengths)).unwrap();
    // Reference symbols own whole strokes.
    lengths[3] = 15;
    assert!(annotation.validate_for(&source(&lengths)).is_err());
    lengths[3] = 14;
    lengths[10] = 16;
    assert!(annotation.validate_for(&source(&lengths)).is_err());
    assert!(annotation.validate_for(&source(&lengths[..10])).is_err());

    let decode = |edit: &dyn Fn(&mut Value)| {
        let mut value: Value = serde_json::from_str(ANNOTATION).unwrap();
        edit(&mut value);
        serde_json::from_value::<MathAnnotation>(value).map_err(|e| e.to_string())
    };
    // `truth` and `result` must be present, even as null.
    assert!(decode(&|v| {
        v["regions"][0].as_object_mut().unwrap().remove("result");
    })
    .is_err());
    // Regions do not share strokes.
    assert!(decode(&|v| v["regions"][1]["strokes"][0] = 4.into()).is_err());
    assert!(decode(&|v| v["regions"][0]["strokes"] = serde_json::json!([])).is_err());
    // Every region stroke belongs to exactly one reference symbol.
    assert!(decode(&|v| v["regions"][0]["strokes"] = serde_json::json!([3, 4, 5])).is_err());
    assert!(
        decode(&|v| v["regions"][0]["truth"]["symbols"][1]["ink"][0]["start"] = 1.into()).is_err()
    );
    assert!(decode(&|v| v["regions"][0]["truth"]["latex"] = "x^2".into()).is_err());
    // Results in annotations are final and use region-local strokes.
    assert!(decode(&|v| v["regions"][1]["result"]["partial"] = true.into()).is_err());
    assert!(decode(
        &|v| v["regions"][1]["result"]["candidates"][0]["symbols"][2]["ink"][0]["stroke"] =
            4.into()
    )
    .is_err());
    assert!(decode(&|v| v["version"] = 2.into()).is_err());
}

#[test]
fn schema_lists_the_vocabulary_and_relations() {
    let schema: Value =
        serde_json::from_str(include_str!("../../../schema/math-result.v1.json")).unwrap();
    let strings = |value: &Value| -> Vec<String> {
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect()
    };
    let labels: Vec<String> = inkcommons_math::Symbol::all()
        .map(|s| s.latex().to_string())
        .collect();
    assert_eq!(strings(&schema["$defs"]["label"]["enum"]), labels);
    let relations: Vec<String> = Relation::ALL.iter().map(|r| r.name().to_string()).collect();
    assert_eq!(
        strings(&schema["$defs"]["relation"]["properties"]["relation"]["enum"]),
        relations
    );
    assert_eq!(
        strings(&schema["properties"]["vocabulary"]["enum"]),
        MATH_VOCABULARIES
    );
    assert_eq!(MATH_VOCABULARIES[0], MATH_VOCABULARY);
}
