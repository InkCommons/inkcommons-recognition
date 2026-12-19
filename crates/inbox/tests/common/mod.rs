//! Synthetic capture ZIPs for the tests. No real handwriting.
#![allow(dead_code)]
use inkcommons_inbox::ingest::Context;
use inkcommons_inbox::zip;
use serde_json::{json, Value};
use std::path::PathBuf;

/// A fresh private root under the target directory.
pub fn root(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "inbox-{name}-{}",
        inkcommons_inbox::util::random_hex(6).unwrap()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn context(name: &str) -> Context {
    let mut ctx = Context::new(root(name));
    ctx.date = Some("2026-01-02".into());
    ctx
}

/// One InkML document in the word capture profile (collection.mjs).
fn word_inkml(truth: &str, language: &str, strokes: usize) -> String {
    let traces: Vec<String> = (0..strokes)
        // Each trace ends with a lift point (pressure 0), left out of the range.
        .map(|i| {
            format!(
                "{} 1 0 0.25, {} 4 3.5 0.5, {} 5 4 0",
                i * 10,
                i * 10 + 2,
                i * 10 + 3
            )
        })
        .collect();
    let ids: Vec<String> = (0..strokes).map(|i| format!("\"t{i}\"")).collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<ink xmlns="http://www.w3.org/2003/InkML">
  <context>
    <traceFormat>
      <channel name="X" type="decimal"/>
      <channel name="Y" type="decimal"/>
      <channel name="T" type="decimal" units="ms"/>
      <channel name="F" type="decimal"/>
    </traceFormat>
  </context>
  <annotation type="truth">{truth}</annotation>
  <annotation type="source">inkcommons-capture</annotation>
  <annotation type="language">{language}</annotation>
  <annotation type="inkcommons-profile" encoding="application/json">{{"version":1,"traceIds":[{}],"truthSpans":[],"recognition":null}}</annotation>
{}
</ink>
"#,
        ids.join(","),
        traces
            .iter()
            .enumerate()
            .map(|(i, t)| format!("  <trace xml:id=\"t{i}\">{t}</trace>"))
            .collect::<Vec<_>>()
            .join("\n")
    )
}

/// The manifest of a v2 word capture with two samples, as the evaluate page writes it.
pub fn words_manifest(evaluation: bool, training: bool, licence: bool, run: bool) -> Value {
    let mut m = json!({
        "version": 2, "list": "fr", "language": "fr", "device": "tablet",
        "input": {"method": "stylus-screen", "guessed": "stylus-screen"},
        "units": {"X": "CSS px", "Y": "CSS px", "T": "ms from first point of sample", "F": "PointerEvent.pressure"},
        "contributor": {"version": 1, "credit": "named", "name": "Test Writer",
                        "uses": {"evaluation": evaluation, "training": training}},
        "publishable": licence && evaluation,
        "samples": [
            {"id": "word-0001", "file": "word-0001.inkml", "prompt": "été", "corrected": false,
             "pointerTypes": ["pen", "pen"]},
            {"id": "word-0002", "file": "word-0002.inkml", "prompt": "chat", "corrected": true,
             "pointerTypes": ["pen"]},
        ],
    });
    if licence {
        m["licence"] = json!({"id": "CC-BY-4.0",
            "url": "https://creativecommons.org/licenses/by/4.0/legalcode.en", "accepted": true});
    }
    if run {
        let reading = |text: &str, errors: u64, cer: f64| {
            json!({"text": text, "errors": errors, "cer": cer,
            "model": {"id": "InkCommons/test-model", "revision": "local"}, "outputType": "text",
            "decoding": {"beam": 4}})
        };
        m["samples"][0]["reading"] = reading("été", 0, 0.0);
        m["samples"][1]["reading"] = reading("chal", 1, 0.25);
        m["run"] = json!({"at": "2026-01-02T03:04:05.678Z", "set": "words", "count": 2, "skipped": 0,
            "exact": 1, "cer": 0.125, "threshold": {"exact": 0.5, "cer": 0.2}, "low": false});
    }
    m
}

pub fn words_zip_from(manifest: &Value) -> Vec<u8> {
    let a = word_inkml("été", "fr", 2);
    let b = word_inkml("chats", "fr", 1);
    let m = serde_json::to_string_pretty(manifest).unwrap() + "\n";
    zip::write(&[
        ("word-0001.inkml", a.as_bytes()),
        ("word-0002.inkml", b.as_bytes()),
        ("refs.tsv", "word-0001\tété\nword-0002\tchats\n".as_bytes()),
        ("manifest.json", m.as_bytes()),
    ])
}

pub fn words_zip(evaluation: bool, training: bool, licence: bool, run: bool) -> Vec<u8> {
    words_zip_from(&words_manifest(evaluation, training, licence, run))
}

macro_rules! fixture {
    ($set:literal, $file:literal) => {
        (
            $file,
            include_bytes!(concat!(
                "../../../corpora/tests/data/math-capture/",
                $set,
                "/",
                $file
            ))
            .as_slice(),
        )
    };
}

/// Maths capture on list v1 (test), from the engine-written corpus fixture.
pub fn math_v1_zip() -> Vec<u8> {
    zip::write(&[
        fixture!("licensed", "formula-0001.inkml"),
        fixture!("licensed", "formula-0002.inkml"),
        fixture!("licensed", "formula-0003.inkml"),
        fixture!("licensed", "refs.tsv"),
        fixture!("licensed", "manifest.json"),
    ])
}

/// Maths capture on list v2 (dev).
pub fn math_v2_zip() -> Vec<u8> {
    zip::write(&[
        fixture!("dev", "formula-0001.inkml"),
        fixture!("dev", "formula-0002.inkml"),
        fixture!("dev", "refs.tsv"),
        fixture!("dev", "manifest.json"),
    ])
}

/// Maths capture without the licence.
pub fn math_unlicensed_zip() -> Vec<u8> {
    zip::write(&[
        fixture!("unlicensed", "formula-0001.inkml"),
        fixture!("unlicensed", "refs.tsv"),
        fixture!("unlicensed", "manifest.json"),
    ])
}

/// The same maths capture with training also allowed by the contributor
/// (the fixtures allow evaluation only). Entries keep the page's order.
pub fn allow_training(zip_bytes: &[u8]) -> Vec<u8> {
    let files = zip::read(zip_bytes, &Default::default()).unwrap();
    let mut m: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
    m["contributor"]["uses"]["training"] = Value::Bool(true);
    let m = serde_json::to_string_pretty(&m).unwrap() + "\n";
    let mut entries: Vec<(&str, &[u8])> = files
        .iter()
        .filter(|(n, _)| n.ends_with(".inkml"))
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    entries.push(("refs.tsv", files["refs.tsv"].as_slice()));
    entries.push(("manifest.json", m.as_bytes()));
    zip::write(&entries)
}

/// Maths session of the Evaluate page's list (math-eval-v1, split eval-extra).
pub fn math_eval_zip() -> Vec<u8> {
    zip::write(&[
        fixture!("eval", "formula-0001.inkml"),
        fixture!("eval", "formula-0002.inkml"),
        fixture!("eval", "formula-0003.inkml"),
        fixture!("eval", "refs.tsv"),
        fixture!("eval", "manifest.json"),
    ])
}

macro_rules! multiline_fixture {
    ($set:literal, $file:literal) => {
        (
            $file,
            include_bytes!(concat!(
                "../../../corpora/tests/data/multiline-capture/",
                $set,
                "/",
                $file
            ))
            .as_slice(),
        )
    };
}

/// Multi-line capture in French: p01 and p08 (dev prompts) and p09 (a test
/// prompt), with stroke-to-line truth.
pub fn multiline_fr_zip() -> Vec<u8> {
    zip::write(&[
        multiline_fixture!("fr", "lines-0001.inkml"),
        multiline_fixture!("fr", "lines-0002.inkml"),
        multiline_fixture!("fr", "lines-0003.inkml"),
        multiline_fixture!("fr", "refs.tsv"),
        multiline_fixture!("fr", "manifest.json"),
    ])
}

/// Multi-line capture without the licence.
pub fn multiline_unlicensed_zip() -> Vec<u8> {
    zip::write(&[
        multiline_fixture!("unlicensed", "lines-0001.inkml"),
        multiline_fixture!("unlicensed", "refs.tsv"),
        multiline_fixture!("unlicensed", "manifest.json"),
    ])
}

/// The French multi-line capture keeping only its first sample (p01, a dev
/// prompt), with the contributor's training tick.
pub fn multiline_dev_only_zip() -> Vec<u8> {
    let files = zip::read(&multiline_fr_zip(), &Default::default()).unwrap();
    let mut m: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
    m["samples"].as_array_mut().unwrap().truncate(1);
    m["contributor"]["uses"]["training"] = Value::Bool(true);
    let m = serde_json::to_string_pretty(&m).unwrap() + "\n";
    let refs = String::from_utf8(files["refs.tsv"].clone()).unwrap();
    let first = format!("{}\n", refs.lines().next().unwrap());
    zip::write(&[
        ("lines-0001.inkml", files["lines-0001.inkml"].as_slice()),
        ("refs.tsv", first.as_bytes()),
        ("manifest.json", m.as_bytes()),
    ])
}
