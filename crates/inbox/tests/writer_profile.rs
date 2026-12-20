//! The optional writer profile of capture manifests (ADR 0042): accepted with
//! closed values in every capture kind and in sessions, shown on the capture
//! page, counted in aggregates, reported by `request … list/export` and
//! removed by `erase`. Synthetic captures and fake addresses only.
mod common;

use common::*;
use inkcommons_inbox::ingest::{ingest_bytes, read_log};
use inkcommons_inbox::{store, util, writers, zip};
use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

const ADDRESS: &str = "writer@example.org";

/// The same single-run ZIP with its manifest edited, entries in the page's order.
fn edit_zip(bytes: &[u8], edit: impl FnOnce(&mut Value)) -> Vec<u8> {
    let files = zip::read(bytes, &Default::default()).unwrap();
    let mut m: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
    edit(&mut m);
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

fn words_with(writer: Value) -> Vec<u8> {
    let mut m = words_manifest(true, false, true, false);
    m["writer"] = writer;
    words_zip_from(&m)
}

fn full() -> Value {
    json!({"version": 1, "language": "fr", "learnedIn": "FR", "handedness": "left"})
}

#[test]
fn every_capture_kind_accepts_the_profile() {
    let ctx = context("writer-kinds");
    let zips = [
        ("words", words_with(full())),
        ("math", edit_zip(&math_v2_zip(), |m| m["writer"] = full())),
        (
            "multiline",
            edit_zip(&multiline_fr_zip(), |m| m["writer"] = full()),
        ),
        (
            "line",
            edit_zip(&line_zip("test", &["h09"], false), |m| m["writer"] = full()),
        ),
    ];
    for (kind, bytes) in zips {
        let r = ingest_bytes(&ctx, &bytes, &format!("{kind}.zip"), "bob");
        assert_eq!(r["status"], "accepted", "{kind}: {r}");
        assert_eq!(r["writer"], full(), "{kind}");
    }
    // The capture page shows it; a capture without the key shows null (not asked).
    let id = read_log(&ctx)[0]["destination"]
        .as_str()
        .unwrap()
        .trim_start_matches("captures/")
        .to_string();
    let l = store::open(&ctx, &id).unwrap();
    assert_eq!(store::meta(&l)["writer"], full());
    let r = ingest_bytes(&ctx, &words_zip(true, false, true, true), "old.zip", "bob");
    let id = r["destination"]
        .as_str()
        .unwrap()
        .trim_start_matches("captures/");
    let l = store::open(&ctx, id).unwrap();
    assert_eq!(store::meta(&l)["writer"], Value::Null);
}

#[test]
fn skipped_and_partial_profiles_are_kept_as_written() {
    let ctx = context("writer-partial");
    for (i, w) in [
        json!({"version": 1}),
        json!({"version": 1, "handedness": "both"}),
        json!({"version": 1, "language": "other", "learnedIn": "SN"}),
    ]
    .into_iter()
    .enumerate()
    {
        let r = ingest_bytes(&ctx, &words_with(w.clone()), &format!("{i}.zip"), "bob");
        assert_eq!(r["status"], "accepted", "{r}");
        assert_eq!(r["writer"], w);
    }
}

#[test]
fn values_outside_the_lists_are_refused() {
    let ctx = context("writer-refused");
    for bad in [
        json!({"version": 1, "language": "fr-FR"}),
        json!({"version": 1, "learnedIn": "fr"}),
        json!({"version": 1, "handedness": "ambidextrous"}),
        json!({"version": 1, "nationality": "FR"}),
        json!({"version": 2}),
        json!({}),
    ] {
        let r = ingest_bytes(&ctx, &words_with(bad.clone()), "bad.zip", "bob");
        assert_eq!(r["status"], "rejected", "{bad}");
        assert!(r["reasons"][0].as_str().unwrap().contains("writer"), "{r}");
    }
    // A version 1 manifest predates the profile.
    let mut m = words_manifest(false, false, false, false);
    for k in [
        "contributor",
        "licence",
        "publishable",
        "input",
        "draw",
        "run",
    ] {
        m.as_object_mut().unwrap().remove(k);
    }
    m["version"] = json!(1);
    m["writer"] = full();
    let r = ingest_bytes(&ctx, &words_zip_from(&m), "v1.zip", "bob");
    assert_eq!(r["status"], "rejected", "{r}");
}

#[test]
fn a_session_shares_one_profile_with_its_runs() {
    let ctx = context("writer-session");
    let bytes = session_zip_with(|s, _| s["writer"] = json!({"version": 1, "learnedIn": "BE"}));
    let r = ingest_bytes(&ctx, &bytes, "s.zip", "bob");
    assert_eq!(r["status"], "session", "{r}");
    let runs: Vec<Value> = read_log(&ctx)
        .into_iter()
        .filter(|e| e["status"] != "session")
        .collect();
    assert_eq!(runs.len(), 3);
    for run in &runs {
        assert_eq!(run["writer"], json!({"version": 1, "learnedIn": "BE"}));
    }
    // A run may not state its own profile.
    let ctx = context("writer-session-run");
    let bytes = session_zip_with(|_, run3| run3["writer"] = json!({"version": 1}));
    let r = ingest_bytes(&ctx, &bytes, "s.zip", "bob");
    assert_eq!(r["status"], "rejected", "{r}");
}

#[test]
fn the_coverage_table_counts_groups_only() {
    let ctx = context("writer-table");
    ingest_bytes(&ctx, &words_with(full()), "a.zip", "bob");
    ingest_bytes(
        &ctx,
        &words_with(json!({"version": 1, "handedness": "right"})),
        "b.zip",
        "bob",
    );
    ingest_bytes(&ctx, &words_zip(true, false, true, true), "c.zip", "bob");
    // One session of three runs counts as one upload.
    ingest_bytes(
        &ctx,
        &session_zip_with(|s, _| s["writer"] = json!({"version": 1, "handedness": "right"})),
        "s.zip",
        "bob",
    );
    let t = writers::table(&ctx);
    let row = |field: &str, value: &str| {
        t["fields"][field]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["value"] == value)
            .cloned()
            .unwrap_or(Value::Null)
    };
    assert_eq!(row("handedness", "right")["uploads"], 2);
    assert_eq!(row("handedness", "left")["uploads"], 1);
    assert_eq!(row("handedness", "not asked")["uploads"], 1);
    assert_eq!(row("language", "not stated")["uploads"], 2);
    assert_eq!(row("learnedIn", "FR")["samples"], 2);
    assert_eq!(t["min_group"], 5);
    // Aggregates only: no capture, file or sender in the table.
    let text = t.to_string();
    for needle in ["captures/", ".zip", "bob", "word-0001"] {
        assert!(!text.contains(needle), "{needle} in {text}");
    }
}

struct Cli {
    dir: PathBuf,
    cfg: PathBuf,
}

impl Cli {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "inkinbox-writer-{name}-{}",
            util::random_hex(6).unwrap()
        ));
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let cfg = dir.join("ingest.toml");
        fs::write(
            &cfg,
            format!(
                "private_root = \"{}\"\nrebuild_math = false\n",
                dir.join("private").display()
            ),
        )
        .unwrap();
        Self { dir, cfg }
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_inkinbox"))
            .args(args)
            .arg("--config")
            .arg(&self.cfg)
            .env_remove("INKCOMMONS_PRIVATE")
            .env("USER", "tester")
            .output()
            .unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }

    fn register(&self) -> String {
        fs::read_to_string(self.dir.join("private/consent/register.json")).unwrap()
    }
}

#[test]
fn requests_list_export_and_erase_the_profile() {
    let s = Cli::new("requests");
    let path = s.dir.join("a.zip");
    fs::write(&path, words_with(full())).unwrap();
    let (code, out, err) = s.run(&[
        "ingest",
        path.to_str().unwrap(),
        "--from",
        ADDRESS,
        "--received",
        "2026-01-02",
        "--subject",
        "[InkCommons] Contribution",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(s.register().contains("\"learnedIn\": \"FR\""));

    let (code, out, err) = s.run(&["request", ADDRESS, "list"]);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("writer language fr, learnedIn FR, handedness left"),
        "{out}"
    );

    let export = s.dir.join("export");
    let (code, _, err) = s.run(&["request", ADDRESS, "export", export.to_str().unwrap()]);
    assert_eq!(code, 0, "{err}");
    let access: Value =
        serde_json::from_str(&fs::read_to_string(export.join("access.json")).unwrap()).unwrap();
    assert_eq!(access["entries"][0]["captures"][0]["writer"], full());
    fs::remove_dir_all(&export).unwrap();

    let (code, out, err) = s.run(&["request", ADDRESS, "erase", "--confirm"]);
    assert_eq!(code, 0, "{out}{err}");
    let register = s.register();
    for needle in ["learnedIn", "handedness", "\"writer\""] {
        assert!(!register.contains(needle), "{needle} left in the register");
    }
    let log = fs::read_to_string(s.dir.join("private/ingest/log.jsonl")).unwrap_or_default();
    assert!(!log.contains("learnedIn"), "{log}");
}
