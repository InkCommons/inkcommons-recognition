//! Select fixed test lines for the device benchmark and compute native references.
use inkcommons_recognizer::preprocess::preprocess;
use inkcommons_recognizer::{CtcRecognizer, Options, Recognizer};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::{env, fs, path::Path};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().collect();
    let [_, model, corpus] = args.as_slice() else {
        return Err("usage: lines MODEL_DIRECTORY CORPUS_DIRECTORY".into());
    };
    let model = Path::new(model);
    let corpus = Path::new(corpus);
    let model = CtcRecognizer::from_bytes(
        &fs::read(model.join("model.safetensors"))?,
        &fs::read(model.join("model.alphabet.txt"))?,
    )?;
    for language in ["fr", "en"] {
        let mut counts = BTreeMap::new();
        let options = Options {
            languages: vec![language.into()],
            ..Default::default()
        };
        for entry in
            fs::read_to_string(corpus.join(format!("test/{language}/index.jsonl")))?.lines()
        {
            let row: Value = serde_json::from_str(entry)?;
            let path = row["path"].as_str().ok_or("missing path")?;
            let xml = fs::read_to_string(corpus.join(path))?;
            let (doc, profile) = inkcommons_inkml::profile::read(&xml)?;
            if row["reference_version"] != 1 || profile.language.as_deref() != Some(language) {
                return Err("expected matching v1 test profile".into());
            }
            let words = profile
                .truth
                .ok_or("missing truth")?
                .split_whitespace()
                .count();
            if !matches!(words, 1 | 3 | 8) {
                continue;
            }
            let count = counts.entry(words).or_insert(0);
            if *count == 10 {
                continue;
            }
            *count += 1;
            let ink = &doc.ink;
            let frames = preprocess(ink, model.feature_config())?.rows.len();
            println!(
                "{}",
                json!({
                    "language":language, "words":words, "frames":frames, "points":ink.point_count(),
                    "path":path, "id":row["id"], "writer":row["writer"],
                    "beam":model.recognize(ink, &options)?, "greedy":model.recognize_greedy(ink, &options)?
                })
            );
            if counts.len() == 3 && counts.values().all(|&n| n == 10) {
                break;
            }
        }
        if counts.len() != 3 || counts.values().any(|&n| n != 10) {
            return Err("need ten test samples per word count and language".into());
        }
    }
    Ok(())
}
