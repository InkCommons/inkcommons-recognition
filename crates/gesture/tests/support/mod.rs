use inkcommons_recognizer::CtcRecognizer;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{env, fs, path::PathBuf};

// One small BiLSTM, xorshift32 seed 7.
pub fn random_model(alphabet: &str) -> CtcRecognizer {
    biased_model(alphabet, 0.)
}

// The same model with `bias` added to the last (blank) class: a large bias
// makes every forced alignment low-confidence.
pub fn biased_model(alphabet: &str, bias: f32) -> CtcRecognizer {
    let classes = alphabet.lines().count();
    let mut header = json!({"__metadata__": {
        "architecture":"bilstm-ctc-v1", "layers":"1", "hidden":"4", "classes":classes.to_string(), "inputs":"3",
        "features_version":"1", "step":"0.15", "baseline":"0", "slant":"0",
        "alphabet_sha256":hex::encode(Sha256::digest(alphabet)),
        "id":"test/random", "version":"1", "languages":"fr,en", "training_commit":"untrained"
    }});
    let mut seed = 7u32;
    let mut data = Vec::new();
    let mut tensor = |name: &str, shape: &[usize]| {
        let start = data.len();
        for _ in 0..shape.iter().product::<usize>() {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            data.extend(((seed >> 24) as f32 / 128. - 1.).to_le_bytes());
        }
        header[name] = json!({"dtype":"F32","shape":shape,"data_offsets":[start, data.len()]});
    };
    for dir in ["forward", "backward"] {
        tensor(&format!("0.{dir}.Wi"), &[16, 3]);
        tensor(&format!("0.{dir}.Wh"), &[16, 4]);
        tensor(&format!("0.{dir}.bias"), &[16]);
    }
    tensor("head.weight", &[classes, 8]);
    tensor("head.bias", &[classes]);
    let end = data.len();
    let last = f32::from_le_bytes(data[end - 4..].try_into().unwrap()) + bias;
    data[end - 4..].copy_from_slice(&last.to_le_bytes());
    let mut bytes = serde_json::to_vec(&header).unwrap();
    bytes.resize(bytes.len().next_multiple_of(8), b' ');
    let weights = [(bytes.len() as u64).to_le_bytes().to_vec(), bytes, data].concat();
    CtcRecognizer::from_bytes(&weights, alphabet.as_bytes()).unwrap()
}

#[allow(dead_code)]
pub fn trained_model() -> CtcRecognizer {
    let dir = PathBuf::from(env::var_os("INKCOMMONS_TRAINED_DIR").unwrap());
    let weights = fs::read(dir.join("model.safetensors")).unwrap();
    assert_eq!(
        hex::encode(Sha256::digest(&weights)),
        "de33929c32362ad3f152961169c1202289bb1a3348927861ff7e32a57234eef4"
    );
    let alphabet = fs::read(dir.join("model.alphabet.txt")).unwrap();
    CtcRecognizer::from_bytes(&weights, &alphabet).unwrap()
}
