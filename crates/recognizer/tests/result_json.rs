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

mod v2 {
    use super::{json, source, Value, FINAL, PARTIAL};
    use inkcommons_recognizer::v2::{ImageSource, Recognition};

    const INK: &str = include_str!("../../../schema/examples/recognition-result.v2.ink.json");
    const IMAGE: &str = include_str!("../../../schema/examples/recognition-result.v2.image.json");
    const MIXED: &str = include_str!("../../../schema/examples/recognition-result.v2.mixed.json");

    #[test]
    fn promotes_only_valid_v1_and_writes_v2() {
        let promoted: Recognition = serde_json::from_str(PARTIAL).unwrap();
        assert_eq!(promoted, serde_json::from_str(INK).unwrap());
        let final_result: Recognition = serde_json::from_str(FINAL).unwrap();
        final_result
            .validate_for(Some(&source(&[12, 2, 2, 2])), None)
            .unwrap();
        assert_eq!(final_result.candidates[0].spans[1].ink[1].stroke, 1);
        assert!(serde_json::from_str::<Recognition>(
            &FINAL.replace("\"version\": 1", "\"version\": 2")
        )
        .is_err());
        assert!(serde_json::from_str::<Recognition>(
            &INK.replace("\"version\": 2", "\"version\": 1")
        )
        .is_err());
        assert!(serde_json::from_str::<inkcommons_recognizer::Recognition>(INK).is_err());
    }

    #[test]
    fn examples_round_trip_and_check_actual_sources() {
        for example in [INK, IMAGE, MIXED] {
            let result: Recognition = serde_json::from_str(example).unwrap();
            assert_eq!(
                serde_json::to_value(result).unwrap(),
                serde_json::from_str::<Value>(example).unwrap()
            );
        }
        let mixed: Recognition = serde_json::from_str(MIXED).unwrap();
        let image = mixed.image.as_ref();
        mixed
            .validate_for(Some(&source(&[4, 1, 8])), image)
            .unwrap();
        assert!(mixed.validate_for(None, image).is_err());
        assert!(mixed
            .validate_for(Some(&source(&[4, 1, 7])), image)
            .is_err());
        let page: Recognition = serde_json::from_str(IMAGE).unwrap();
        let mut actual = ImageSource {
            id: "page-3".into(),
            revision: "r7".into(),
            width: 40,
            height: 96,
            orientation: 90,
        };
        page.validate_for(None, Some(&actual)).unwrap();
        actual.revision = "r8".into();
        assert!(page.validate_for(None, Some(&actual)).is_err());
        assert!(page.validate_for(None, None).is_err());
    }

    #[test]
    fn rejects_invalid_snapshots_and_polygons() {
        let original: Value = serde_json::from_str(IMAGE).unwrap();
        for (path, value) in [
            ("/version", json!(3)),
            ("/image", Value::Null),
            ("/image/id", json!(" ")),
            ("/image/width", json!(0)),
            ("/image/orientation", json!(45)),
            ("/candidates/1/score", json!(0.99)),
            ("/candidates/0/spans/0/chars/end", json!(2)),
            ("/candidates/0/spans/0/regions", json!([])),
            (
                "/candidates/0/spans/0/regions/0/polygon",
                json!([[0, 0], [1, 1], [2, 2]]),
            ),
            (
                "/candidates/0/spans/0/regions/0/polygon",
                json!([[0, 0], [2, 2], [0, 2], [2, 0]]),
            ),
            ("/candidates/0/spans/0/regions/0/polygon/0", json!([41, 0])),
            ("/candidates/0/spans/0/regions/0/polygon/0", json!([-1, 0])),
            ("/candidates/0/spans/0/regions/0/polygon/0", json!([0.5, 0])),
        ] {
            let mut bad = original.clone();
            *bad.pointer_mut(path).unwrap() = value;
            assert!(
                serde_json::from_value::<Recognition>(bad).is_err(),
                "{path}"
            );
        }
        let mut bad = original;
        bad.as_object_mut().unwrap().remove("image");
        bad["candidates"] = json!([]);
        assert!(serde_json::from_value::<Recognition>(bad).is_err());
    }

    #[test]
    fn checks_geometry_and_version_on_write_without_overflow() {
        let mut result: Recognition = serde_json::from_str(IMAGE).unwrap();
        let max = u32::MAX;
        let image = result.image.as_mut().unwrap();
        image.width = max;
        image.height = max;
        result.candidates[0].spans[0].regions[0].polygon =
            vec![[0, 0], [0, max], [max, max], [max, 0]];
        serde_json::to_string(&result).unwrap();
        result.candidates[0].spans[0].regions[0].polygon.pop();
        result.candidates[0].spans[0].regions[0].polygon.pop();
        assert!(serde_json::to_string(&result).is_err());
        result.candidates.clear();
        serde_json::to_string(&result).unwrap();
        result.version = 1;
        assert!(serde_json::to_string(&result).is_err());
    }
}
