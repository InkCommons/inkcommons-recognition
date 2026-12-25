//! Test-time augmentation presets (ADR 0053): one implementation for the
//! evaluation kit, batch requests and the final reading of a session.
use inkcommons_recognizer::decode::BeamOptions;
use inkcommons_recognizer::marks::MarkOrder;
use inkcommons_recognizer::{
    Augment, CtcRecognizer, IncrementalRecognizer, Ink, Options, Point, Recognition, Stroke, Tta,
    TTA_POOL,
};
use serde_json::json;
use sha2::{Digest, Sha256};

const ALPHABET: &str = "é\n<blank>\na\n";

// Seeded random BiLSTM, as in crates/wasm/examples/smoke.rs.
fn model() -> CtcRecognizer {
    let mut header = json!({"__metadata__": {
        "architecture":"bilstm-ctc-v1", "layers":"1", "hidden":"2", "classes":"3", "inputs":"3",
        "features_version":"1", "step":"0.2", "baseline":"0", "slant":"0",
        "alphabet_sha256":hex::encode(Sha256::digest(ALPHABET)),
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

/// Slanted zigzag lines of growing length, the last with a delayed mark.
fn lines() -> Vec<Ink> {
    let zigzag = |x0: f32, n: usize, slant: f32| Stroke {
        points: (0..n)
            .map(|k| {
                let y = if k % 2 == 0 { 1.0 } else { 0.0 };
                Point::new(x0 + 0.25 * k as f32 + slant * (1.0 - y), y)
            })
            .collect(),
    };
    let mut out = Vec::new();
    for (i, slant) in [0.0f32, 0.3, -0.2, 0.5].into_iter().enumerate() {
        let strokes = (0..=i)
            .map(|w| zigzag(w as f32 * 3.0, 6 + 3 * w, slant))
            .collect();
        out.push(Ink { strokes });
    }
    let mut marked = out[2].clone();
    marked.strokes.push(Stroke {
        points: vec![Point::new(0.4, -0.5), Point::new(0.3, -0.3)],
    });
    out.push(marked);
    out
}

fn options(max_candidates: usize) -> Options {
    Options {
        languages: vec!["fr".into()],
        max_candidates,
        mark_order: MarkOrder::Strokes,
        ..Default::default()
    }
}

fn beams() -> [BeamOptions<'static>; 2] {
    [
        BeamOptions::default(),
        BeamOptions {
            width: 1,
            ..Default::default()
        },
    ]
}

fn check(result: &Recognition, ink: &Ink, limit: usize) {
    result.validate_for(ink).unwrap();
    assert!(result.candidates.len() <= limit);
    for pair in result.candidates.windows(2) {
        assert!(pair[0].score >= pair[1].score, "{:?}", result.candidates);
    }
}

#[test]
fn presets_are_the_evaluation_kit_call() {
    let model = model();
    for ink in lines() {
        for beam in beams() {
            for limit in [1, 3, 8] {
                let options = options(limit);
                let five = model
                    .recognize_tta(&ink, &options, beam, Tta::Five)
                    .unwrap();
                // `inkrec --tta default` with the default pool.
                let eval = model
                    .recognize_augmented(&ink, &options, beam, &Augment::DEFAULT, TTA_POOL)
                    .unwrap();
                assert_eq!(five, eval);
                check(&five, &ink, limit);
                let three = model
                    .recognize_tta(&ink, &options, beam, Tta::Three)
                    .unwrap();
                let eval = model
                    .recognize_augmented(&ink, &options, beam, &Tta::SHEARS, TTA_POOL)
                    .unwrap();
                assert_eq!(three, eval);
                check(&three, &ink, limit);
                let off = model.recognize_tta(&ink, &options, beam, Tta::Off).unwrap();
                assert_eq!(
                    off,
                    model.recognize_with_beam(&ink, &options, beam).unwrap()
                );
            }
        }
    }
}

#[test]
fn session_final_reading_equals_the_batch_reading() {
    let model = model();
    for ink in lines() {
        for tta in [Tta::Off, Tta::Three, Tta::Five] {
            for beam in beams() {
                for preview in [false, true] {
                    let options = options(3);
                    let mut session = IncrementalRecognizer::new(&model, &options);
                    for stroke in &ink.strokes {
                        session.add_stroke(stroke.clone());
                    }
                    if preview {
                        // Previews stay plain and greedy whatever the final setting.
                        let partial = session.partial().unwrap();
                        assert!(partial.partial && partial.candidates.len() <= 1);
                    }
                    let finished = session.finish_with_tta(beam, tta).unwrap();
                    let batch = model.recognize_tta(&ink, &options, beam, tta).unwrap();
                    assert_eq!(finished, batch, "{tta:?} preview {preview}");
                    assert!(!finished.partial);
                }
            }
        }
    }
}

#[test]
fn no_candidates_and_empty_ink_follow_the_plain_reading() {
    let model = model();
    let ink = &lines()[1];
    let none = model
        .recognize_tta(ink, &options(0), BeamOptions::default(), Tta::Five)
        .unwrap();
    assert!(none.candidates.is_empty());
    assert!(model
        .recognize_tta(
            &Ink::default(),
            &options(3),
            BeamOptions::default(),
            Tta::Five
        )
        .is_err());
}
