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

/// Held-out line capture built from the synthetic multi-line ink, one sample
/// per prompt id (all of one split), each ink re-annotated with its prompt.
/// `training`: the contributor's training tick.
pub fn line_zip(split: &str, prompts: &[&str], training: bool) -> Vec<u8> {
    use inkcommons_eval::line_prompts;
    use sha2::{Digest, Sha256};
    let list = line_prompts::repository();
    let ml = zip::read(&multiline_fr_zip(), &Default::default()).unwrap();
    let ml_manifest: Value = serde_json::from_slice(&ml["manifest.json"]).unwrap();
    let ink = String::from_utf8(ml["lines-0003.inkml"].clone()).unwrap();
    let ml_sample = &ml_manifest["samples"][2];
    let mut samples = Vec::new();
    let mut refs = String::new();
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for (i, id) in prompts.iter().enumerate() {
        let p = list.get(id).unwrap();
        let name = format!("line-{:04}", i + 1);
        let doc = ink
            .replace(
                "<annotation type=\"truth\">Le vent souffle sur la colline et les feuilles dansent autour de la petite maison blanche.</annotation>",
                &format!("<annotation type=\"truth\">{}</annotation>", p.text.replace('<', "&lt;").replace('>', "&gt;")),
            )
            .replace("inkcommons-multiline-capture", "inkcommons-line-heldout-capture")
            .replace("<annotation type=\"prompt\">p08</annotation>", &format!("<annotation type=\"prompt\">{id}</annotation>"));
        files.push((format!("{name}.inkml"), doc.into_bytes()));
        refs.push_str(&format!("{name}\t{id}\t{}\n", p.text));
        samples.push(json!({
            "id": name, "file": format!("{name}.inkml"), "prompt": id, "text": p.text,
            "category": p.category, "outputType": p.output_type.name(), "lang": "fr",
            "confirmed": true, "pointerTypes": ml_sample["pointerTypes"], "guides": ml_sample["guides"],
        }));
    }
    let mut m = ml_manifest.clone();
    m["kind"] = json!("line");
    m["split"] = json!(split);
    m["prompts"] = json!({
        "list": line_prompts::LIST_ID, "version": list.version,
        "sha256": format!("{:x}", Sha256::digest(line_prompts::LIST)),
    });
    m["contributor"]["uses"]["training"] = Value::Bool(training);
    m["samples"] = json!(samples);
    let m = serde_json::to_string_pretty(&m).unwrap() + "\n";
    let mut entries: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    entries.push(("refs.tsv", refs.as_bytes()));
    entries.push(("manifest.json", m.as_bytes()));
    zip::write(&entries)
}

/// The Evaluate fixture capture rewritten as a list 4 (`math-v4`) capture on
/// `prompts`, three of them, each formula written as its prompt.
pub fn math_v4_zip(prompts: [&str; 3]) -> Vec<u8> {
    math_list_zip(4, prompts)
}

/// The Evaluate fixture capture rewritten as a capture on list `version`
/// (4 or 5) on `prompts`, three of them, each written as its prompt.
pub fn math_list_zip(version: u32, prompts: [&str; 3]) -> Vec<u8> {
    use inkcommons_eval::math_prompts;
    use sha2::{Digest, Sha256};
    let list = math_prompts::list_in(math_prompts::LIST_ID, version).unwrap();
    let source = math_prompts::source(version).unwrap();
    let files = zip::read(&math_eval_zip(), &zip::Limits::default()).unwrap();
    let mut m: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
    m["prompts"] = json!({"list": math_prompts::LIST_ID, "version": version,
        "sha256": format!("{:x}", Sha256::digest(source))});
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    let mut refs = String::new();
    for (i, new) in prompts.into_iter().enumerate() {
        let id = format!("formula-{:04}", i + 1);
        let s = &mut m["samples"][i];
        let (old, old_latex) = (
            s["prompt"].as_str().unwrap().to_string(),
            s["latex"].as_str().unwrap().to_string(),
        );
        let latex = list.get(new).unwrap().canonical.clone();
        s["prompt"] = new.into();
        s["latex"] = latex.clone().into();
        s.as_object_mut().unwrap().remove("reading");
        refs.push_str(&format!("{id}\t{new}\t{latex}\n"));
        let ink = String::from_utf8(files[&format!("{id}.inkml")].clone())
            .unwrap()
            .replace(&format!(">{old_latex}<"), &format!(">{latex}<"))
            .replace(&format!(">{old}<"), &format!(">{new}<"));
        out.push((format!("{id}.inkml"), ink.into_bytes()));
    }
    out.push(("refs.tsv".into(), refs.into_bytes()));
    let text = serde_json::to_string_pretty(&m).unwrap() + "\n";
    out.push(("manifest.json".into(), text.into_bytes()));
    let entries: Vec<(&str, &[u8])> = out
        .iter()
        .map(|(n, d)| (n.as_str(), d.as_slice()))
        .collect();
    zip::write(&entries)
}

macro_rules! session_fixture {
    ($file:literal) => {
        (
            $file,
            include_bytes!(concat!(
                "../../../corpora/tests/data/session-capture/",
                $file
            ))
            .as_slice(),
        )
    };
}

/// The synthetic session of docs/data/session-capture.md: a words run, a
/// maths run on list 2 (dev) and a multi-line run on p01, p08 (dev) and p09
/// (test), its manifest edited by `edit`.
pub fn session_zip_with(edit: impl FnOnce(&mut Value, &mut Value)) -> Vec<u8> {
    let files = [
        session_fixture!("run-01/word-0001.inkml"),
        session_fixture!("run-01/word-0002.inkml"),
        session_fixture!("run-01/word-0003.inkml"),
        session_fixture!("run-01/refs.tsv"),
        session_fixture!("run-02/formula-0001.inkml"),
        session_fixture!("run-02/formula-0002.inkml"),
        session_fixture!("run-02/refs.tsv"),
        session_fixture!("run-03/lines-0001.inkml"),
        session_fixture!("run-03/lines-0002.inkml"),
        session_fixture!("run-03/lines-0003.inkml"),
        session_fixture!("run-03/refs.tsv"),
    ];
    let mut session: Value = serde_json::from_slice(session_fixture!("manifest.json").1).unwrap();
    let mut run3: Value =
        serde_json::from_slice(session_fixture!("run-03/manifest.json").1).unwrap();
    edit(&mut session, &mut run3);
    let session = session.to_string();
    let run3 = run3.to_string();
    let mut all: Vec<(&str, &[u8])> = files.to_vec();
    all.push(session_fixture!("run-01/manifest.json"));
    all.push(session_fixture!("run-02/manifest.json"));
    all.push(("run-03/manifest.json", run3.as_bytes()));
    all.push(("manifest.json", session.as_bytes()));
    zip::write(&all)
}

pub fn session_zip() -> Vec<u8> {
    session_zip_with(|_, _| {})
}

/// A v2 words capture whose two samples have these texts (prompt, reference
/// and InkML truth), training allowed.
pub fn words_zip_texts(texts: [&str; 2]) -> Vec<u8> {
    let mut m = words_manifest(true, true, true, false);
    m["samples"][0]["prompt"] = json!(texts[0]);
    m["samples"][1]["prompt"] = json!(texts[1]);
    m["samples"][1]["corrected"] = json!(false);
    let a = word_inkml(texts[0], "fr", 2);
    let b = word_inkml(texts[1], "fr", 1);
    let refs = format!("word-0001\t{}\nword-0002\t{}\n", texts[0], texts[1]);
    let m = serde_json::to_string_pretty(&m).unwrap() + "\n";
    zip::write(&[
        ("word-0001.inkml", a.as_bytes()),
        ("word-0002.inkml", b.as_bytes()),
        ("refs.tsv", refs.as_bytes()),
        ("manifest.json", m.as_bytes()),
    ])
}
