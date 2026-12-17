use inkcommons_recognizer::{CtcRecognizer, Error, Ink, Options, Point, Recognizer, Stroke};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const ALPHABET: &[u8] = "é\n<blank>\na\n".as_bytes();

// One unit per direction. A strong head bias gives one predictable span.
fn weights(change: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut header = json!({"__metadata__": {
        "architecture":"bilstm-ctc-v1", "layers":"1", "hidden":"1", "classes":"3", "inputs":"3",
        "features_version":"1", "step":"0.5", "baseline":"0", "slant":"0",
        "alphabet_sha256":format!("{:x}", Sha256::digest(ALPHABET)),
        "id":"unit", "version":"2", "languages":"fr,en", "training_commit":"untrained"
    }});
    let mut data = Vec::new();
    let mut tensor = |name: &str, shape: &[usize], values: &[f32]| {
        let start = data.len();
        data.extend(values.iter().flat_map(|x| x.to_le_bytes()));
        header[name] = json!({"dtype":"F32","shape":shape,"data_offsets":[start, data.len()]});
    };
    for dir in ["forward", "backward"] {
        tensor(&format!("0.{dir}.Wi"), &[4, 3], &[0.2; 12]);
        tensor(&format!("0.{dir}.Wh"), &[4, 1], &[0.1; 4]);
        tensor(&format!("0.{dir}.bias"), &[4], &[0.; 4]);
    }
    tensor("head.weight", &[3, 2], &[1., 0., 0., 0., 0., 1.]);
    tensor("head.bias", &[3], &[1000., 0., 0.]);
    change(&mut header);
    let mut bytes = serde_json::to_vec(&header).unwrap();
    bytes.resize(bytes.len().next_multiple_of(8), b' ');
    [(bytes.len() as u64).to_le_bytes().to_vec(), bytes, data].concat()
}

#[test]
fn recognizes_with_model_settings_and_preserves_ink() {
    let model = CtcRecognizer::from_bytes(&weights(|_| {}), ALPHABET).unwrap();
    let mut options = Options::default();
    assert_eq!(model.languages(), ["fr", "en"]);
    assert_eq!(
        model.recognize(&Ink::default(), &options),
        Err(Error::EmptyInk)
    );
    let ink = Ink {
        strokes: vec![
            Stroke::default(),
            Stroke {
                points: vec![Point::new(1., 1.), Point::new(1., 2.)],
            },
        ],
    };
    let saved = ink.clone();
    options.languages = vec!["es".into()];
    assert_eq!(
        model.recognize(&ink, &options),
        Err(Error::UnsupportedLanguage)
    );
    options.languages.extend(["en".into(), "fr".into()]);
    options.max_candidates = 1;
    let result = model.recognize(&ink, &options).unwrap();
    assert_eq!(model.recognize_greedy(&ink, &options).unwrap(), result);
    assert_eq!(ink, saved);
    result.validate_for(&ink).unwrap();
    assert_eq!(result.language, "en");
    assert_eq!(result.model.id, "unit");
    assert_eq!(result.model.version, "2");
    assert_eq!(result.candidates.len(), 1);
    let best = result.best().unwrap();
    assert_eq!(best.text, "é");
    assert_eq!(best.spans[0].ink[0].stroke, 1);
    assert_eq!(best.spans[0].ink[0].end, 2);
    options.max_candidates = 0;
    assert!(model
        .recognize(&ink, &options)
        .unwrap()
        .candidates
        .is_empty());
}

#[test]
fn direction_alignment_and_state_reset() {
    let model = CtcRecognizer::from_bytes(&weights(|_| {}), ALPHABET).unwrap();
    let frames = [[0., 0., 1.]; 3];
    let logits = model.logits(&frames).unwrap();
    assert!(logits[0] < logits[6] && logits[2] > logits[8]);
    assert!((logits[0] - 1000. - logits[8]).abs() < 0.0001);
    assert!(model
        .log_probs(&frames[..1])
        .unwrap()
        .iter()
        .all(|v| v.is_finite() && *v <= 0.));
    assert_eq!(model.logits(&frames).unwrap(), logits);
    assert!(model.logits(&[[f32::NAN; 3]]).is_err());
    assert!(model.logits(&[]).unwrap().is_empty());
}

#[test]
fn rejects_bad_model_or_mismatched_alphabet() {
    let bad = |bytes: &[u8]| assert!(CtcRecognizer::from_bytes(bytes, ALPHABET).is_err());
    let mut bytes = weights(|_| {});
    assert!(CtcRecognizer::from_bytes(&bytes, "a\n<blank>\né\n".as_bytes()).is_err());
    bad(&bytes[..5]);
    bad(&bytes[..bytes.len() - 1]);
    let end = bytes.len();
    bytes[end - 4..].copy_from_slice(&f32::NAN.to_le_bytes());
    bad(&bytes);
    for (key, value) in [
        ("hidden", "0"),
        ("layers", "18446744073709551615"),
        ("classes", "4"),
        ("inputs", "2"),
        ("features_version", "2"),
        ("architecture", "unknown"),
        ("step", "0"),
        ("slant", "NaN"),
        ("languages", "bad_tag"),
        ("training_commit", " "),
    ] {
        bad(&weights(|h| h["__metadata__"][key] = json!(value)));
    }
    bad(&weights(|h| h["head.bias"]["dtype"] = json!("I32")));
    bad(&weights(|h| h["head.weight"]["shape"] = json!([2, 3])));
    bad(&weights(|h| {
        let wi = h.as_object_mut().unwrap().remove("0.forward.Wi").unwrap();
        h["unknown"] = wi;
    }));
    bad(&weights(|h| {
        h["head.bias"]["data_offsets"] = json!([0, 12])
    }));
}
