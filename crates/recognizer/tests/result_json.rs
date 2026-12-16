#![cfg(feature = "serde")]

use inkcommons_recognizer::{Ink, Point, Recognition, SpanKind, Stroke, RESULT_VERSION};
use serde_json::{json, Value};

const FINAL: &str = include_str!("../../../schema/examples/recognition-result.fr.json");
const PARTIAL: &str = include_str!("../../../schema/examples/recognition-result.partial.json");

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

fn round_trip(example: &str, lengths: &[usize]) -> Recognition {
    let result: Recognition = serde_json::from_str(example).unwrap();
    assert_eq!(result.version, RESULT_VERSION);
    result.validate_for(&source(lengths)).unwrap();
    let encoded = serde_json::to_string(&result).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&encoded).unwrap(),
        serde_json::from_str::<Value>(example).unwrap()
    );
    assert_eq!(
        serde_json::from_str::<Recognition>(&encoded).unwrap(),
        result
    );
    result
}

#[test]
fn ranked_candidates_share_ink_across_word_and_character_spans() {
    let result = round_trip(FINAL, &[12, 2, 2, 2]);
    assert!(!result.partial);
    assert_eq!(result.candidates.len(), 2);
    let best = result.best().unwrap();
    assert_eq!(best.text, "été");
    assert_eq!(best.spans[0].kind, SpanKind::Word);
    assert_eq!(best.spans[0].chars, 0..3);
    assert_eq!(best.spans[1].kind, SpanKind::Character);
    assert_eq!(best.spans[1].ink[1].stroke, 1);
    assert!(result.candidates[1].spans.is_empty());
}

#[test]
fn partial_uses_scalar_offsets_even_for_supplementary_characters() {
    let mut result = round_trip(PARTIAL, &[9, 5]);
    assert!(result.partial);
    let candidate = &mut result.candidates[0];
    assert_eq!(candidate.text.chars().nth(3), Some('𝓐'));
    assert_eq!(candidate.spans[1].chars, 3..4);
    // 𝓐 occupies two UTF-16 code units, but there is no fifth scalar.
    candidate.spans[1].chars = 4..5;
    assert!(serde_json::to_string(&result).is_err());
}

#[test]
fn source_bounds_are_checked_separately() {
    let result: Recognition = serde_json::from_str(FINAL).unwrap();
    assert!(result.validate_for(&source(&[12, 2, 2])).is_err());
    assert!(result.validate_for(&source(&[11, 2, 2, 2])).is_err());
}

#[test]
fn rejects_invalid_snapshots_on_read() {
    let example: Value = serde_json::from_str(FINAL).unwrap();
    for (path, invalid) in [
        ("/version", json!(2)),
        ("/language", json!("fr_FR")),
        ("/model/id", json!(" ")),
        ("/model/version", json!("")),
        ("/candidates/0/score", json!(1.1)),
        ("/candidates/1/score", json!(-0.1)),
        ("/candidates/1/score", json!(0.95)),
        ("/candidates/1/text", json!("")),
        ("/candidates/0/spans/0/chars/end", json!(4)),
        ("/candidates/0/spans/1/chars/end", json!(2)),
        ("/candidates/0/spans/1/ink", json!([])),
        ("/candidates/0/spans/1/ink/0/start", json!(4)),
        ("/candidates/0/spans/1/ink/0/stroke", json!(4294967296u64)),
    ] {
        let mut bad = example.clone();
        *bad.pointer_mut(path).unwrap() = invalid;
        assert!(
            serde_json::from_value::<Recognition>(bad).is_err(),
            "{path}"
        );
    }
}

#[test]
fn rejects_non_finite_scores_and_allows_abstention() {
    let mut result: Recognition = serde_json::from_str(FINAL).unwrap();
    result.candidates[0].score = f64::NAN;
    assert!(serde_json::to_string(&result).is_err());
    result.candidates.clear();
    assert!(result.best().is_none());
    assert!(serde_json::to_string(&result).is_ok());
}
