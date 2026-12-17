//! Greedy evaluation of one frozen inksynth split, in index order (fr, en).
use inkcommons_inkml::profile;
use inkcommons_recognizer::{CtcRecognizer, Options};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;
use std::fs;
use std::path::{Component, Path};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Deserialize)]
struct Row {
    id: u64,
    path: String,
    hand: String,
    unit: String,
    reference_version: u32,
}

#[derive(Default)]
struct Tables {
    refs: String,
    hyps: String,
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn run(weights: &Path, corpus: &Path, split: &str, out: &Path) -> Result<()> {
    if !matches!(split, "train" | "valid" | "test") {
        return Err("expected train, valid or test".into());
    }
    let bytes = fs::read(weights)?;
    let alphabet = fs::read(weights.with_extension("alphabet.txt"))?;
    let model = CtcRecognizer::from_bytes(&bytes, &alphabet)?;
    let data = fs::read(corpus.join("manifest.json"))?;
    let manifest: Value = serde_json::from_slice(&data)?;
    if manifest["version"] != 1 {
        return Err("expected an inksynth v1 manifest".into());
    }

    let mut ids = HashSet::new();
    let mut tables = BTreeMap::<String, Tables>::new();
    let mut hashes = BTreeMap::new();
    for lang in ["fr", "en"] {
        let options = Options {
            languages: vec![lang.into()],
            max_candidates: 1,
        };
        let group = format!("{split}/{lang}");
        let index = fs::read_to_string(corpus.join(&group).join("index.jsonl"))?;
        hashes.insert(lang, sha256(index.as_bytes()));
        if manifest["counts"][&group] != index.lines().count() || index.is_empty() {
            return Err(format!("incomplete index for {group}").into());
        }
        for line in index.lines() {
            let row: Row = serde_json::from_str(line)?;
            let path = Path::new(&row.path);
            if row.reference_version != 1
                || !matches!(row.unit.as_str(), "word" | "line")
                || !path.starts_with(&group)
                || !path.components().all(|c| matches!(c, Component::Normal(_)))
                || manifest["hands"][&row.hand] != split
                || !ids.insert(row.id)
            {
                return Err(format!("invalid index entry for sample {}", row.id).into());
            }
            let xml = fs::read_to_string(corpus.join(path))?;
            let (doc, annotations) = profile::read(&xml)?;
            if annotations.hand.as_ref() != Some(&row.hand)
                || annotations.language.as_deref() != Some(lang)
            {
                return Err(format!("profile/index mismatch for {}", row.path).into());
            }
            let truth = annotations.truth.ok_or("missing truth annotation")?;
            if truth.contains(['\n', '\r']) {
                return Err("line break in reference".into());
            }
            let result = model.recognize_greedy(&doc.ink, &options)?;
            let hyp = result.best().map_or("", |c| c.text.as_str());
            for key in [String::new(), lang.into(), format!("{lang}/{}", row.unit)] {
                let t = tables.entry(key).or_default();
                writeln!(t.refs, "{}\t{truth}", row.id)?;
                writeln!(t.hyps, "{}\t{hyp}", row.id)?;
            }
        }
    }

    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(out)?;
    for (group, t) in tables {
        let dir = out.join(group);
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("refs.tsv"), t.refs)?;
        fs::write(dir.join("hyps.tsv"), t.hyps)?;
    }
    let run = json!({
        "inkrec": env!("CARGO_PKG_VERSION"), "decoder": "greedy", "split": split,
        "samples": ids.len(), "corpus": corpus, "manifest_sha256": sha256(&data),
        "index_sha256": hashes, "weights": weights, "model_sha256": sha256(&bytes),
        "alphabet_sha256": sha256(&alphabet)
    });
    fs::write(out.join("run.json"), serde_json::to_vec_pretty(&run)?)?;
    Ok(())
}
