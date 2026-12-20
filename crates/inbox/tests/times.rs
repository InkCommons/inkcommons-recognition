//! When samples were written: the optional `startedAt` and `endedAt` of the
//! capture manifests and the InkML context timestamp (docs/data/math-capture.md,
//! docs/data/contribution-protocol.md, docs/spec/inkml-profile.md).
//! Synthetic ink only.
mod common;

use common::*;
use inkcommons_inbox::ingest::ingest_bytes;
use inkcommons_inbox::{store, zip};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;

/// Written by the site's writer, with times (site-capture-zips.mjs).
const SITE_NUMBERS: &[u8] = include_bytes!("data/site/numbers.zip");
/// Written by the site's writer, without times (an older page).
const SITE_WORDS: &[u8] = include_bytes!("data/site/words-adapted.zip");

fn rezip(bytes: &[u8], edit: impl FnOnce(&mut BTreeMap<String, Vec<u8>>)) -> Vec<u8> {
    let mut files = zip::read(bytes, &zip::Limits::default()).unwrap();
    edit(&mut files);
    let entries: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_slice()))
        .collect();
    zip::write(&entries)
}

fn replace(files: &mut BTreeMap<String, Vec<u8>>, name: &str, from: &str, to: &str) {
    let text = String::from_utf8(files[name].clone()).unwrap();
    assert!(text.contains(from), "{name}: {from}");
    files.insert(name.into(), text.replace(from, to).into_bytes());
}

fn manifest(files: &mut BTreeMap<String, Vec<u8>>, edit: impl FnOnce(&mut Value)) {
    let mut m: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
    edit(&mut m);
    files.insert(
        "manifest.json".into(),
        (serde_json::to_string_pretty(&m).unwrap() + "\n").into_bytes(),
    );
}

fn sample_times(bytes: &[u8], file: &str) -> (String, String) {
    let files = zip::read(bytes, &zip::Limits::default()).unwrap();
    let m: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
    let s = m["samples"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["file"] == file)
        .unwrap();
    (
        s["startedAt"].as_str().unwrap().into(),
        s["endedAt"].as_str().unwrap().into(),
    )
}

/// Every way a sample's times can be wrong, on the first sample of a ZIP
/// whose samples all have times; each is rejected with a reason.
fn rejections(name: &str, good: &[u8], file: &str, id: &str) {
    let (start, end) = sample_times(good, file);
    let stamp = format!("<timestamp xml:id=\"start\" timeString=\"{start}\"/>");
    let set = |key: &'static str, value: Value| {
        move |files: &mut BTreeMap<String, Vec<u8>>| {
            manifest(files, |m| m["samples"][0][key] = value)
        }
    };
    let drop = |key: &'static str| {
        move |files: &mut BTreeMap<String, Vec<u8>>| {
            manifest(files, |m| {
                m["samples"][0].as_object_mut().unwrap().remove(key);
            })
        }
    };
    type Edit = Box<dyn FnOnce(&mut BTreeMap<String, Vec<u8>>)>;
    let cases: Vec<(&str, Edit, &str)> = vec![
        (
            "no milliseconds",
            Box::new(set("startedAt", json!(start[..19].to_string() + "Z"))),
            "startedAt",
        ),
        (
            "an offset",
            Box::new(set("endedAt", json!(end.replace('Z', "+00:00")))),
            "endedAt",
        ),
        (
            "not a real date",
            Box::new(set("startedAt", json!("2026-02-30T10:00:00.000Z"))),
            "startedAt",
        ),
        ("a number", Box::new(set("endedAt", json!(1))), "endedAt"),
        ("null", Box::new(set("startedAt", Value::Null)), "startedAt"),
        (
            "only startedAt",
            Box::new(drop("endedAt")),
            "both or neither",
        ),
        (
            "only endedAt",
            Box::new(drop("startedAt")),
            "both or neither",
        ),
        (
            "end before start",
            Box::new(set("endedAt", json!("2026-12-19T00:00:00.000Z"))),
            "before startedAt",
        ),
        (
            "another InkML timestamp",
            Box::new({
                let (stamp, file) = (stamp.clone(), file.to_string());
                move |files: &mut BTreeMap<String, Vec<u8>>| {
                    let other = stamp.replace(&start, &format!("{}999Z", &start[..20]));
                    replace(files, &file, &stamp, &other)
                }
            }),
            "timestamp differs",
        ),
        (
            "no InkML timestamp",
            Box::new({
                let (stamp, file) = (stamp.clone(), file.to_string());
                move |files: &mut BTreeMap<String, Vec<u8>>| {
                    replace(files, &file, &format!("\n    {stamp}"), "")
                }
            }),
            "no timestamp",
        ),
        (
            "an InkML timestamp without times",
            Box::new(|files: &mut BTreeMap<String, Vec<u8>>| {
                manifest(files, |m| {
                    let s = m["samples"][0].as_object_mut().unwrap();
                    s.remove("startedAt");
                    s.remove("endedAt");
                })
            }),
            "timestamp without startedAt",
        ),
    ];
    for (case, edit, why) in cases {
        let bad = rezip(good, edit);
        let r = ingest_bytes(&context(&format!("{name}-{case}")), &bad, "a.zip", "bob");
        assert_eq!(r["status"], "rejected", "{name}: {case}: {r}");
        let reasons = r["reasons"].to_string();
        assert!(
            reasons.contains(why) && reasons.contains(id),
            "{name}: {case}: {r}"
        );
    }
}

#[test]
fn words_with_and_without_times_are_accepted_and_kept_as_written() {
    let ctx = context("times-words");
    let r = ingest_bytes(&ctx, SITE_NUMBERS, "inkcommons-evaluate.zip", "bob");
    assert_eq!(r["status"], "accepted", "{r}");
    // The private words index copies them unchanged.
    let index = fs::read_to_string(ctx.words_index()).unwrap();
    let rows: Vec<Value> = index
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(rows[0]["startedAt"], "2026-12-19T10:04:10.250Z");
    assert_eq!(rows[0]["endedAt"], "2026-12-19T10:04:10.282Z");
    assert_eq!(rows[2]["startedAt"], "2026-12-19T10:04:12.250Z");
    // The viewer gets them per sample, and the capture's writing span.
    let id = r["destination"]
        .as_str()
        .unwrap()
        .rsplit('/')
        .next()
        .unwrap();
    let l = store::open(&ctx, id).unwrap();
    let s = store::sample(&l, &l.capture.samples[1]);
    assert_eq!(s["started_at"], "2026-12-19T10:04:11.250Z");
    assert_eq!(s["ended_at"], "2026-12-19T10:04:11.282Z");
    let dates = inkcommons_inbox::dates::of(&l, &Default::default(), &Default::default());
    assert_eq!(
        dates["captured"],
        json!({"first": {"at": "2026-12-19T10:04:10.250Z"},
               "last": {"at": "2026-12-19T10:04:12.282Z"}, "basis": "samples"})
    );

    let ctx = context("times-words-none");
    let r = ingest_bytes(&ctx, SITE_WORDS, "inkcommons-evaluate.zip", "bob");
    assert_eq!(r["status"], "accepted", "{r}");
    let index = fs::read_to_string(ctx.words_index()).unwrap();
    assert!(index.lines().all(|l| {
        let row: Value = serde_json::from_str(l).unwrap();
        row["startedAt"].is_null() && row["endedAt"].is_null()
    }));
}

#[test]
fn bad_word_times_are_rejected() {
    rejections(
        "times-words-bad",
        SITE_NUMBERS,
        "word-0001.inkml",
        "word-0001",
    );
}

#[test]
fn maths_with_and_without_times_are_accepted() {
    // The dev fixture has times, the licensed one none.
    for (name, bytes) in [("v2", math_v2_zip()), ("v1", math_v1_zip())] {
        let r = ingest_bytes(
            &context(&format!("times-math-{name}")),
            &bytes,
            "a.zip",
            "bob",
        );
        assert_eq!(r["status"], "accepted", "{name}: {r}");
    }
    let (start, end) = sample_times(&math_v2_zip(), "formula-0001.inkml");
    assert_eq!(
        (start.as_str(), end.as_str()),
        ("2026-12-19T09:00:00.000Z", "2026-12-19T09:00:02.274Z")
    );
}

#[test]
fn bad_maths_times_are_rejected() {
    rejections(
        "times-math-bad",
        &math_v2_zip(),
        "formula-0001.inkml",
        "formula-0001",
    );
}

#[test]
fn the_viewer_shows_sample_times_in_local_time_with_utc_kept() {
    // The card and the enlarged view show started_at → ended_at through
    // sampleTimeNode: local time from Intl (no forced zone), the UTC value in
    // <time datetime> and its title.
    let js = include_str!("../assets/app.js");
    let start = js
        .find("function sampleTimeNode(s)")
        .expect("sampleTimeNode");
    let body = &js[start..start + js[start..].find("\n}\n").unwrap()];
    assert!(body.contains("el('time', fmt.format(d))") && body.contains("e.dateTime = iso"));
    assert!(body.contains("s.started_at") && body.contains("s.ended_at"));
    assert!(!body.contains("timeZone"));
    assert!(js.contains("const written = sampleTimeNode(s);"));
    assert!(js.contains("const written = sampleTimeNode(shown);"));
    assert!(include_str!("../assets/index.html").contains("id=\"viewer-written\""));
}
