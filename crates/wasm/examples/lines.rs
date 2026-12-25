//! Select fixed lines for the device benchmark and compute native references.
//!
//! usage: lines MODEL_DIRECTORY CORPUS_DIRECTORY [--split SPLIT] [--lm LM_DIRECTORY] [--time]
//!
//! Every mode of the benchmark is read natively: `beam` and `greedy` as in
//! M3.3 (no LM), and with `--lm` the shipped decoder (`lm`, the Wasm
//! defaults with `LM_DIRECTORY/{fr,en}-4.lm`) and its final-reading TTA
//! presets (`lm_tta3`, `lm_tta5`, ADR 0051). Without `--lm` the presets
//! are `tta3` and `tta5` on the plain beam. `--time` adds native warm
//! timings with the warm-up and repeats of `bench.mjs`.
use inkcommons_recognizer::decode::{BeamOptions, LanguageModel};
use inkcommons_recognizer::preprocess::preprocess;
use inkcommons_recognizer::{CtcRecognizer, Ink, Options, Recognition, Recognizer, Tta};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::time::Instant;
use std::{env, fs, path::Path};

const WARMUP: usize = 1;
const REPEATS: usize = 4;

struct Line {
    row: Map<String, Value>,
    language: &'static str,
    ink: Ink,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let (mut split, mut lm_dir, mut time) = ("test".to_string(), None, false);
    let mut rest = args.get(2..).unwrap_or_default();
    loop {
        rest = match rest {
            [flag, value, tail @ ..] if flag == "--split" => {
                split = value.clone();
                tail
            }
            [flag, value, tail @ ..] if flag == "--lm" => {
                lm_dir = Some(value.clone());
                tail
            }
            [flag, tail @ ..] if flag == "--time" => {
                time = true;
                tail
            }
            [] => break,
            _ => return Err(usage()),
        }
    }
    let [model, corpus] = args.get(..2).ok_or_else(usage)? else {
        return Err(usage());
    };
    let model = Path::new(model);
    let corpus = Path::new(corpus);
    let model = CtcRecognizer::from_bytes(
        &fs::read(model.join("model.safetensors"))?,
        &fs::read(model.join("model.alphabet.txt"))?,
    )?;
    let mut lms = BTreeMap::new();
    if let Some(dir) = &lm_dir {
        for language in ["fr", "en"] {
            let bytes = fs::read(Path::new(dir).join(format!("{language}-4.lm")))?;
            lms.insert(language, LanguageModel::from_bytes(&bytes)?);
        }
    }
    let lines = select(&model, corpus, &split)?;
    let modes: &[&str] = if lms.is_empty() {
        &["beam", "greedy", "tta3", "tta5"]
    } else {
        &["beam", "greedy", "lm", "lm_tta3", "lm_tta5"]
    };
    let read = |mode: &str, line: &Line| -> Result<Recognition, Box<dyn std::error::Error>> {
        let options = Options {
            languages: vec![line.language.into()],
            ..Default::default()
        };
        // The Wasm defaults with a loaded LM (crates/wasm/src/lib.rs).
        let shipped = |lm| BeamOptions {
            width: 4,
            lm: Some(lm),
            lm_order: 4,
            lm_weight: 0.35,
            word_bonus: 1.5,
            char_bonus: 1.0,
            ..Default::default()
        };
        let ink = &line.ink;
        Ok(match mode {
            "beam" => model.recognize(ink, &options)?,
            "greedy" => model.recognize_greedy(ink, &options)?,
            "tta3" => model.recognize_tta(ink, &options, BeamOptions::default(), Tta::Three)?,
            "tta5" => model.recognize_tta(ink, &options, BeamOptions::default(), Tta::Five)?,
            _ => {
                let beam = shipped(&lms[line.language]);
                let tta = match mode {
                    "lm" => Tta::Off,
                    "lm_tta3" => Tta::Three,
                    _ => Tta::Five,
                };
                model.recognize_tta(ink, &options, beam, tta)?
            }
        })
    };
    let mut timings: Vec<Map<String, Value>> = vec![Map::new(); lines.len()];
    if time {
        for &mode in modes {
            for pass in 0..WARMUP + REPEATS {
                for (i, line) in lines.iter().enumerate() {
                    let start = Instant::now();
                    read(mode, line)?;
                    let ms = start.elapsed().as_secs_f64() * 1e3;
                    if pass >= WARMUP {
                        let list = timings[i].entry(mode).or_insert_with(|| json!([]));
                        list.as_array_mut().expect("a list").push(json!(ms));
                    }
                }
            }
        }
    }
    for (i, line) in lines.iter().enumerate() {
        let mut row = line.row.clone();
        for &mode in modes {
            row.insert(mode.into(), json!(read(mode, line)?));
        }
        if time {
            row.insert("native_ms".into(), Value::Object(timings[i].clone()));
        }
        println!("{}", Value::Object(row));
    }
    Ok(())
}

fn usage() -> Box<dyn std::error::Error> {
    "usage: lines MODEL_DIRECTORY CORPUS_DIRECTORY [--split SPLIT] [--lm LM_DIRECTORY] [--time]"
        .into()
}

/// The first ten lines with each of 1, 3 and 8 words per language.
fn select(
    model: &CtcRecognizer,
    corpus: &Path,
    split: &str,
) -> Result<Vec<Line>, Box<dyn std::error::Error>> {
    let mut lines = Vec::new();
    for language in ["fr", "en"] {
        let mut counts = BTreeMap::new();
        for entry in
            fs::read_to_string(corpus.join(format!("{split}/{language}/index.jsonl")))?.lines()
        {
            let row: Value = serde_json::from_str(entry)?;
            let path = row["path"].as_str().ok_or("missing path")?;
            let xml = fs::read_to_string(corpus.join(path))?;
            let (doc, profile) = inkcommons_inkml::profile::read(&xml)?;
            if row["reference_version"] != 1 || profile.language.as_deref() != Some(language) {
                return Err(format!("expected matching v1 {split} profile").into());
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
            let ink = doc.ink;
            let frames = preprocess(&ink, model.feature_config())?.rows.len();
            let row = json!({
                "language":language, "words":words, "frames":frames, "points":ink.point_count(),
                "path":path, "id":row["id"], "writer":row["writer"],
            });
            let Value::Object(row) = row else {
                unreachable!()
            };
            lines.push(Line { row, language, ink });
            if counts.len() == 3 && counts.values().all(|&n| n == 10) {
                break;
            }
        }
        if counts.len() != 3 || counts.values().any(|&n| n != 10) {
            return Err(format!("need ten {split} samples per word count and language").into());
        }
    }
    Ok(lines)
}
