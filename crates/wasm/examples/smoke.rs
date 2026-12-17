//! Emit an in-memory Node fixture and independent native Rust answers.
use inkcommons_recognizer::decode::{BeamOptions, LanguageModel};
use inkcommons_recognizer::{CtcRecognizer, Options, Recognizer};
use serde_json::json;
use sha2::{Digest, Sha256};

fn main() {
    let alphabet = "é\n<blank>\na\n";
    let mut header = json!({"__metadata__": {
        "architecture":"bilstm-ctc-v1", "layers":"1", "hidden":"2", "classes":"3", "inputs":"3",
        "features_version":"1", "step":"0.5", "baseline":"0", "slant":"0",
        "alphabet_sha256":format!("{:x}", Sha256::digest(alphabet)),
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
            data.extend(((seed >> 24) as f32 / 128.0 - 1.0).to_le_bytes());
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

    let model = CtcRecognizer::from_bytes(&weights, alphabet.as_bytes()).unwrap();
    let xml =
        r#"<ink><traceGroup><trace>0 0, 0 1, 1 1</trace><trace>1 0</trace></traceGroup></ink>"#;
    let ink = inkcommons_inkml::read(xml).unwrap().ink;
    let options = Options::default();
    let beam = model.recognize(&ink, &options).unwrap();
    let greedy = model.recognize_greedy(&ink, &options).unwrap();
    let unigrams = "inkcommons-char-lm-v1\t-10\n-1\ta\n-1\té\n";
    let lm = format!("{unigrams}-10\taé\n0\téa\n");
    let language = LanguageModel::from_bytes(lm.as_bytes()).unwrap();
    let decode = |beam| model.recognize_with_beam(&ink, &options, beam).unwrap();
    let tuned = decode(BeamOptions {
        width: 4,
        lm: Some(&language),
        lm_weight: 0.35,
        word_bonus: 1.5,
        char_bonus: 1.0,
        ..Default::default()
    });
    // Load only the unigrams to independently check the Wasm suffix limit.
    let unigram = LanguageModel::from_bytes(unigrams.as_bytes()).unwrap();
    let custom = decode(BeamOptions {
        width: 2,
        lm: Some(&unigram),
        lm_weight: 0.65,
        word_bonus: -0.5,
        char_bonus: -0.25,
        ..Default::default()
    });
    println!(
        "{}",
        json!({
            "weights": weights, "alphabet": alphabet, "xml": xml, "beam": beam, "greedy": greedy,
            "lm": lm, "tuned": tuned, "custom": custom
        })
    );
}
