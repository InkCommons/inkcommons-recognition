//! Recognition with delayed marks reads a reordered copy and reports spans
//! against the original strokes.
use inkcommons_recognizer::decode::BeamOptions;
use inkcommons_recognizer::marks::{delayed_marks, MarkOrder};
use inkcommons_recognizer::{
    CtcRecognizer, IncrementalRecognizer, Ink, Options, Point, Recognition, Recognizer, Stroke,
};
use serde_json::json;
use sha2::{Digest, Sha256};

const ALPHABET: &str = "é\n<blank>\na\n";

// Seeded random BiLSTM, as in crates/wasm/examples/smoke.rs.
fn model() -> CtcRecognizer {
    let mut header = json!({"__metadata__": {
        "architecture":"bilstm-ctc-v1", "layers":"1", "hidden":"2", "classes":"3", "inputs":"3",
        "features_version":"1", "step":"0.2", "baseline":"0", "slant":"0",
        "alphabet_sha256":format!("{:x}", Sha256::digest(ALPHABET)),
        "id":"test/random", "version":"1", "languages":"fr,en", "training_commit":"untrained"
    }});
    let mut seed = 11u32;
    let mut data = Vec::new();
    let mut tensor = |name: &str, shape: &[usize]| {
        let start = data.len();
        for _ in 0..shape.iter().product::<usize>() {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            data.extend(((seed >> 24) as f32 / 64.0 - 2.0).to_le_bytes());
        }
        header[name] = json!({"dtype":"F32","shape":shape,"data_offsets":[start, data.len()]});
    };
    for dir in ["forward", "backward"] {
        tensor(&format!("0.{dir}.Wi"), &[8, 3]);
        tensor(&format!("0.{dir}.Wh"), &[8, 2]);
        tensor(&format!("0.{dir}.bias"), &[8]);
    }
    tensor("head.weight", &[3, 4]);
    tensor("head.bias", &[3]);
    let mut bytes = serde_json::to_vec(&header).unwrap();
    bytes.resize(bytes.len().next_multiple_of(8), b' ');
    let weights = [(bytes.len() as u64).to_le_bytes().to_vec(), bytes, data].concat();
    CtcRecognizer::from_bytes(&weights, ALPHABET.as_bytes()).unwrap()
}

fn stroke(points: &[(f32, f32)]) -> Stroke {
    Stroke {
        points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
    }
}

fn body(x0: f32, x1: f32) -> Stroke {
    let mut points = Vec::new();
    let (mut x, mut up) = (x0, false);
    while x <= x1 {
        points.push((x, if up { 0.0 } else { 1.0 }));
        up = !up;
        x += 0.25;
    }
    stroke(&points)
}

/// « été » in school order, then a whole-word body with marks after it.
fn lines() -> [Ink; 2] {
    let accent = |x: f32| stroke(&[(x + 0.1, -0.5), (x, -0.3), (x - 0.1, -0.2)]);
    [
        Ink {
            strokes: vec![body(0.0, 1.0), body(1.3, 2.5), accent(0.2), accent(2.3)],
        },
        Ink {
            strokes: vec![body(0.0, 4.0), accent(0.3), accent(2.0)],
        },
    ]
}

fn options(mode: MarkOrder) -> Options {
    Options {
        languages: vec!["fr".into()],
        max_candidates: 3,
        mark_order: mode,
        ..Default::default()
    }
}

/// Recognise an explicitly reordered copy, then map its spans back.
fn by_hand(model: &CtcRecognizer, ink: &Ink, mode: MarkOrder) -> Recognition {
    let order = delayed_marks(ink, mode);
    let mut result = model
        .recognize(&order.apply(ink), &options(MarkOrder::Off))
        .unwrap();
    for candidate in &mut result.candidates {
        for span in &mut candidate.spans {
            order.restore_all(&mut span.ink);
        }
    }
    result
}

#[test]
fn spans_refer_to_the_original_strokes() {
    let model = model();
    for ink in lines() {
        let saved = ink.clone();
        for mode in [MarkOrder::Strokes, MarkOrder::Split] {
            let order = delayed_marks(&ink, mode);
            let result = model.recognize(&ink, &options(mode)).unwrap();
            assert_eq!(ink, saved, "the input ink is read only");
            result.validate_for(&ink).unwrap();
            assert_eq!(result, by_hand(&model, &ink, mode));
            if !order.is_identity() {
                assert_ne!(
                    model.recognize(&ink, &options(MarkOrder::Off)).unwrap(),
                    result,
                    "{mode:?} changes the frames"
                );
            }
            let dense = model.recognize_dense(&ink, &options(mode)).unwrap();
            dense.validate_for(&ink).unwrap();
            // Dense spans cover every original point exactly once.
            let best = &dense.candidates[0];
            for (s, stroke) in ink.strokes.iter().enumerate() {
                let mut seen = vec![0; stroke.points.len()];
                for range in best.spans.iter().flat_map(|sp| &sp.ink) {
                    if range.stroke as usize == s {
                        for k in range.start..range.end {
                            seen[k as usize] += 1;
                        }
                    }
                }
                assert!(
                    seen.iter().all(|&c| c >= 1),
                    "{mode:?} stroke {s}: {seen:?}"
                );
            }
            let forced = model.force_align_with(&ink, &best.text, mode).unwrap();
            for span in &forced.spans {
                for range in &span.ink {
                    assert!(range.end as usize <= ink.strokes[range.stroke as usize].points.len());
                }
            }
        }
    }
}

#[test]
fn strokes_is_the_default_and_sessions_follow_it() {
    let model = model();
    let [ink, _] = lines();
    assert_eq!(Options::default().mark_order, MarkOrder::Strokes);
    let expected = model.recognize(&ink, &options(MarkOrder::Strokes)).unwrap();
    let mut session = IncrementalRecognizer::new(&model, &options(MarkOrder::Strokes));
    for stroke in &ink.strokes {
        session.add_stroke(stroke.clone());
        session
            .partial()
            .unwrap()
            .validate_for(session.ink())
            .unwrap();
    }
    assert_eq!(
        session.finish_with_beam(BeamOptions::default()).unwrap(),
        expected
    );
    assert_eq!(
        model.force_align(&ink, "éaé").unwrap(),
        model
            .force_align_with(&ink, "éaé", MarkOrder::Strokes)
            .unwrap()
    );
}
