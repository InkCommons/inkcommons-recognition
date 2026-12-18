#![cfg(feature = "profile")]

use inkcommons_inkml::math;
use inkcommons_recognizer::math::MathAnnotation;
use inkcommons_recognizer::{Ink, Point, Stroke};

const ANNOTATION: &str = include_str!("../../../schema/examples/inkml-math-annotation.v1.json");

fn ink() -> Ink {
    let mut lengths = vec![2; 11];
    for (stroke, len) in [(3, 14), (4, 9), (7, 20), (8, 6), (9, 6), (10, 15)] {
        lengths[stroke] = len;
    }
    Ink {
        strokes: lengths
            .into_iter()
            .enumerate()
            .map(|(s, len)| Stroke {
                points: (0..len)
                    .map(|i| Point::new(s as f32 + i as f32 * 0.25, 0.5))
                    .collect(),
            })
            .collect(),
    }
}

fn document() -> String {
    let annotation: MathAnnotation = serde_json::from_str(ANNOTATION).unwrap();
    math::write(&ink(), &annotation, &[("source", "test")]).unwrap()
}

#[test]
fn round_trip_keeps_traces_and_regions() {
    let xml = document();
    assert!(xml.contains(r#"<annotation type="inkcommons-math" encoding="application/json">"#));
    let (doc, annotation) = math::read(&xml).unwrap();
    assert_eq!(doc.ink.strokes.len(), 11);
    assert_eq!(doc.annotation("source"), Some("test"));
    let annotation = annotation.unwrap();
    assert_eq!(annotation, serde_json::from_str(ANNOTATION).unwrap());
    assert_eq!(annotation.regions[1].strokes, [7, 8, 9, 10]);
    // Plain InkML readers still see every trace.
    assert_eq!(inkcommons_inkml::read(&xml).unwrap().ink, doc.ink);
}

#[test]
fn documents_without_maths_have_no_annotation() {
    let xml = inkcommons_inkml::write(&ink(), &[]);
    assert!(math::read(&xml).unwrap().1.is_none());
}

#[test]
fn rejects_invalid_annotations() {
    let xml = document();
    let tag = r#"<annotation type="inkcommons-math" encoding="application/json">"#;
    let start = xml.find(tag).unwrap() + tag.len();
    let end = start + xml[start..].find("</annotation>").unwrap();
    let with_json = |json: &str| format!("{}{}{}", &xml[..start], json, &xml[end..]);
    // Wrong or missing encoding.
    assert!(math::read(&xml.replace(r#" encoding="application/json""#, "")).is_err());
    // Twice.
    let twice = xml.replacen(
        tag,
        &format!("{tag}{}</annotation>\n  {tag}", &xml[start..end]),
        1,
    );
    assert!(math::read(&twice).is_err());
    // Positional arrays for an ink range.
    let positional =
        ANNOTATION.replacen(r#"{ "stroke": 0, "start": 0, "end": 14 }"#, "[0, 0, 14]", 1);
    assert_ne!(positional, ANNOTATION);
    assert!(math::read(&with_json(&positional)).is_err());
    // A region stroke beyond the document, and a stroke length mismatch.
    let missing = ANNOTATION.replace("[7, 8, 9, 10]", "[7, 8, 9, 11]");
    assert!(math::read(&with_json(&missing)).is_err());
    let length = ANNOTATION.replacen(r#""end": 14"#, r#""end": 13"#, 1);
    assert!(math::read(&with_json(&length)).is_err());
    // The writer validates against the ink too.
    let annotation: MathAnnotation = serde_json::from_str(ANNOTATION).unwrap();
    let mut short = ink();
    short.strokes.pop();
    assert!(math::write(&short, &annotation, &[]).is_err());
    assert!(math::write(&ink(), &annotation, &[(math::TYPE, "{}")]).is_err());
}
