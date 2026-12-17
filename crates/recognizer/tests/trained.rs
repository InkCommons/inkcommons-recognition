//! Optional checkpoint diagnostics. The full-split text check uses inkrec batch.
use inkcommons_recognizer::CtcRecognizer;
use serde_json::{from_value, Value};
use sha2::{Digest, Sha256};
use std::{env, fs, path::PathBuf};

fn measure(name: &str, actual: &[f32], expected: &Value, classes: usize) {
    let reference: Vec<f32> = from_value(expected.clone()).unwrap();
    assert_eq!(actual.len(), reference.len());
    let mut max = 0f32;
    let mut above = 0;
    for (&x, &y) in actual.iter().zip(&reference) {
        let delta = (x - y).abs();
        assert!(delta.is_finite());
        max = max.max(delta);
        above += usize::from(delta > 1e-5);
    }
    println!(
        "{name}: {} values, max absolute error {max:e}, {above} above 1e-5",
        actual.len()
    );
    let best = |row: &[f32]| (1..row.len()).fold(0, |i, j| if row[j] > row[i] { j } else { i });
    for (a, b) in actual
        .chunks_exact(classes)
        .zip(reference.chunks_exact(classes))
    {
        assert_eq!(best(a), best(b), "{name} frame argmax");
    }
}

#[test]
#[ignore = "requires a local checkpoint from ml/scripts/train.jl"]
fn trained_frame_agreement() {
    let dir = PathBuf::from(env::var_os("INKCOMMONS_TRAINED_DIR").unwrap());
    let read = |file: &str| fs::read(dir.join(file)).unwrap();
    let run: Value = serde_json::from_slice(&read("run.json")).unwrap();
    let weights = read("model.safetensors");
    assert_eq!(
        run["best"]["sha256"],
        format!("{:x}", Sha256::digest(&weights))
    );
    let model = CtcRecognizer::from_bytes(&weights, &read("model.alphabet.txt")).unwrap();
    let classes = model.alphabet().classes().len();
    let probes: Vec<Value> = serde_json::from_slice(&read("probes.json")).unwrap();
    assert_eq!(probes.len(), 4);
    for probe in probes {
        println!("sample {}", probe["id"]);
        let x: Vec<[f32; 3]> = from_value(probe["features"].clone()).unwrap();
        assert!(!x.is_empty());
        measure(
            "logits",
            &model.logits(&x).unwrap(),
            &probe["logits"],
            classes,
        );
        measure(
            "log_probs",
            &model.log_probs(&x).unwrap(),
            &probe["log_probs"],
            classes,
        );
    }
}
