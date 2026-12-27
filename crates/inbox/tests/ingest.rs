//! Ingest of synthetic capture ZIPs into a temporary private root.
mod common;

use common::*;
use inkcommons_inbox::ingest::{ingest_bytes, ingest_file, read_log, recent};
use inkcommons_inbox::util;
use inkcommons_inbox::zip;
use serde_json::{json, Value};
use std::fs;

fn reasons(report: &Value) -> String {
    report["reasons"].to_string()
}

#[test]
fn a_good_words_zip_is_filed_with_consent_and_indexed() {
    let ctx = context("words");
    let r = ingest_bytes(
        &ctx,
        &words_zip(true, true, true, true),
        "inkcommons-evaluate.zip",
        "alice",
    );
    assert_eq!(r["status"], "accepted", "{r}");
    assert_eq!(r["kind"], "words");
    assert_eq!(r["destination"], "captures/2026-01-02-words-words");
    assert_eq!(r["samples"], 2);
    assert_eq!(r["run"]["exact"], 1);
    assert_eq!(r["run"]["cer"], 0.125);
    assert_eq!(r["pressure"]["min"], 0.25);
    assert_eq!(r["pressure"]["max"], 0.5);
    assert_eq!(r["input"], "stylus-screen");
    assert_eq!(r["corpus"]["rows"], 2);
    // The credit name stays out of the report and the log.
    assert!(!r.to_string().contains("Test Writer"));
    let dir = ctx.private_root.join("captures/2026-01-02-words-words");
    assert_eq!(util::mode(&dir).unwrap(), 0o700);
    assert_eq!(
        util::mode(&dir.join("inkcommons-evaluate.zip")).unwrap(),
        0o600
    );
    let sums = fs::read_to_string(dir.join("SHA256SUMS")).unwrap();
    assert_eq!(
        sums,
        format!(
            "{}  inkcommons-evaluate.zip\n",
            r["sha256"].as_str().unwrap()
        )
    );
    let consent = fs::read_to_string(dir.join("CONSENT.md")).unwrap();
    for part in [
        "Uploaded by: alice",
        "\"Test Writer\"",
        "CC BY 4.0",
        "evaluation and training",
        "stylus-screen",
        "1/2 exact, CER 12.5%",
        "separate explicit go",
    ] {
        assert!(consent.contains(part), "{part}\n{consent}");
    }
    let index = fs::read_to_string(ctx.words_index()).unwrap();
    assert_eq!(index.lines().count(), 2);
    let row: Value = serde_json::from_str(index.lines().nth(1).unwrap()).unwrap();
    assert_eq!(row["text"], "chats");
    assert_eq!(row["language"], "fr");
    assert_eq!(row["training"], true);
    assert_eq!(row["reading_cer"], 0.25);
    assert_eq!(read_log(&ctx).len(), 1);
    let summary = recent(&ctx, 10);
    assert_eq!(summary["samples_accepted"]["input"]["stylus-screen"], 2);
    assert_eq!(
        summary["samples_accepted"]["uses"]["evaluation+training"],
        2
    );
}

#[test]
fn a_v1_words_zip_without_run_files_under_its_list() {
    let ctx = context("words-plain");
    let r = ingest_bytes(&ctx, &words_zip(true, false, true, false), "a.zip", "bob");
    assert_eq!(r["status"], "accepted", "{r}");
    assert_eq!(r["destination"], "captures/2026-01-02-words-fr");
    assert!(r["run"].is_null());
    // The same set again on the same day goes to a new folder, after a change.
    let mut m = words_manifest(true, false, true, false);
    m["device"] = "phone".into();
    let r = ingest_bytes(&ctx, &words_zip_from(&m), "a.zip", "bob");
    assert_eq!(r["destination"], "captures/2026-01-02-words-fr-2", "{r}");
    // The pad's optional guide geometry is accepted and the ZIP kept as written.
    m["device"] = "computer".into();
    m["samples"][0]["guides"] = serde_json::json!({"xHeight": 40, "lineHeight": 153.85, "baselineY": 107.7, "unit": "CSS px"});
    let r = ingest_bytes(&ctx, &words_zip_from(&m), "a.zip", "bob");
    assert_eq!(r["status"], "accepted", "{r}");
    // So is the optional paper shown behind the pad, in each allowed form.
    for paper in [
        serde_json::json!({"paper": "none"}),
        serde_json::json!({"paper": "baseline", "paperSize": 40}),
        serde_json::json!({"paper": "lines", "paperSize": 40}),
        serde_json::json!({"paper": "grid", "paperSize": 30.24}),
        serde_json::json!({"paper": "seyes", "paperSize": 30.24, "margin": 2}),
        serde_json::json!({"paper": "seyes", "margin": 0}),
        serde_json::json!({"paper": "seyes", "paperSize": 30.24, "margin": 1, "ruling": "fr-seyes-2"}),
        serde_json::json!({"paper": "lines", "paperSize": 40, "ruling": "de-lineatur-1"}),
        serde_json::json!({"paper": "grid", "paperSize": 53, "ruling": "cn-tianzige-14"}),
    ] {
        let mut guides = serde_json::json!({"xHeight": 40, "lineHeight": 153.85, "baselineY": 107.7, "unit": "CSS px"});
        guides
            .as_object_mut()
            .unwrap()
            .extend(paper.as_object().unwrap().clone());
        m["samples"][0]["guides"] = guides;
        let r = ingest_bytes(&ctx, &words_zip_from(&m), "a.zip", "bob");
        assert_eq!(r["status"], "accepted", "{paper}: {r}");
    }
}

#[test]
fn readings_after_adaptation_are_accepted_and_checked() {
    let ctx = context("adapted");
    let mut m = words_manifest(true, true, true, true);
    for (i, split) in ["train", "heldout"].into_iter().enumerate() {
        let mut adapted = m["samples"][i]["reading"].clone();
        adapted["adapter"] = "ab".repeat(32).into();
        adapted["split"] = split.into();
        m["samples"][i]["adaptedReading"] = adapted;
    }
    let r = ingest_bytes(&ctx, &words_zip_from(&m), "a.zip", "bob");
    assert_eq!(r["status"], "accepted", "{r}");
    // Every adapted reading names the same adapter.
    m["samples"][1]["adaptedReading"]["adapter"] = "cd".repeat(32).into();
    m["device"] = "phone".into();
    let r = ingest_bytes(&ctx, &words_zip_from(&m), "b.zip", "bob");
    assert!(reasons(&r).contains("adapted reading"), "{r}");
}

#[test]
fn good_maths_zips_go_to_their_list() {
    let ctx = context("math");
    let r = ingest_bytes(&ctx, &math_v1_zip(), "inkcommons-math-capture.zip", "alice");
    assert_eq!(r["status"], "accepted", "{r}");
    assert_eq!(r["kind"], "math");
    assert_eq!(r["list"], "math-v1");
    assert_eq!(r["split"], "test");
    assert_eq!(r["confirmed"], 3);
    assert_eq!(r["destination"], "captures/2026-01-02-math-v1");
    assert_eq!(r["corpus"]["math_corpus"], "skipped");
    let r = ingest_bytes(&ctx, &math_v2_zip(), "set2.zip", "alice");
    assert_eq!(r["status"], "accepted", "{r}");
    assert_eq!(r["split"], "valid");
    assert_eq!(r["input"], "stylus-screen");
    assert_eq!(r["destination"], "captures/2026-01-02-math-v2");
    let consent = fs::read_to_string(
        ctx.private_root
            .join("captures/2026-01-02-math-v2/CONSENT.md"),
    )
    .unwrap();
    assert!(
        consent.contains("Prompt list math-v2 (split valid)"),
        "{consent}"
    );
    assert!(consent.contains("anonymous"));
}

#[test]
fn a_maths_zip_is_copied_to_an_ignored_raw_folder() {
    let ctx0 = context("math-feed");
    let checkout = ctx0.private_root.join("checkout");
    fs::create_dir_all(checkout.join("crates/corpora")).unwrap();
    fs::write(
        checkout.join(".gitignore"),
        "/data/raw/\n/data/generated/\n",
    )
    .unwrap();
    let git = std::process::Command::new("git")
        .arg("init")
        .arg("-q")
        .arg(&checkout)
        .status();
    if !git.is_ok_and(|s| s.success()) {
        return; // No git on this machine: nothing to check.
    }
    let mut ctx = ctx0.clone();
    ctx.private_root = ctx0.private_root.join("private");
    ctx.checkout = Some(checkout.clone());
    ctx.rebuild_math = false;
    let r = ingest_bytes(&ctx, &math_v1_zip(), "m.zip", "alice");
    assert_eq!(r["corpus"]["raw"], "copied", "{r}");
    let sum = r["sha256"].as_str().unwrap();
    let copy = checkout.join(format!(
        "data/raw/inkcommons-volunteer-math/{}.zip",
        &sum[..16]
    ));
    assert_eq!(fs::read(copy).unwrap(), math_v1_zip());
    // A tracked raw folder is refused.
    fs::write(checkout.join(".gitignore"), "").unwrap();
    let r = ingest_bytes(&ctx, &math_v2_zip(), "m2.zip", "alice");
    assert_eq!(r["corpus"]["math_corpus"], "error", "{r}");
}

#[test]
fn personal_and_unlicensed_zips_are_quarantined() {
    let ctx = context("personal");
    let r = ingest_bytes(
        &ctx,
        &words_zip(false, false, false, false),
        "mine.zip",
        "alice",
    );
    assert_eq!(r["status"], "quarantined", "{r}");
    assert!(reasons(&r).contains("personal export"));
    let folder = r["destination"].as_str().unwrap();
    assert!(
        folder.starts_with("ingest/quarantine/2026-01-02-words-"),
        "{folder}"
    );
    let note = fs::read_to_string(ctx.private_root.join(folder).join("NOTE.md")).unwrap();
    assert!(note.contains("quarantined") && note.contains("Uploaded by: alice"));
    assert!(!ctx
        .private_root
        .join("captures")
        .read_dir()
        .unwrap()
        .any(|_| true));
    assert!(!ctx.words_index().exists());
    let r = ingest_bytes(&ctx, &math_unlicensed_zip(), "m.zip", "alice");
    assert_eq!(r["status"], "quarantined", "{r}");
    assert!(reasons(&r).contains("without the CC BY 4.0 licence"));
}

#[test]
fn duplicates_are_rejected_wherever_they_were_filed() {
    let ctx = context("dup");
    let bytes = words_zip(true, false, true, false);
    assert_eq!(
        ingest_bytes(&ctx, &bytes, "a.zip", "u")["status"],
        "accepted"
    );
    let r = ingest_bytes(&ctx, &bytes, "b.zip", "u");
    assert_eq!(r["status"], "rejected");
    assert!(
        reasons(&r).contains("duplicate") && reasons(&r).contains("2026-01-02-words-fr"),
        "{r}"
    );
    // Also against folders filed by hand, through their SHA256SUMS.
    let ctx2 = context("dup-hand");
    let manual = ctx2.private_root.join("captures/2026-01-01-manual");
    fs::create_dir_all(&manual).unwrap();
    let sum = r["sha256"].as_str().unwrap();
    fs::write(manual.join("SHA256SUMS"), format!("{sum}  x.zip\n")).unwrap();
    let r = ingest_bytes(&ctx2, &bytes, "b.zip", "u");
    assert!(reasons(&r).contains("captures/2026-01-01-manual"), "{r}");
    // A quarantined ZIP is a duplicate too.
    let personal = words_zip(false, false, false, false);
    assert_eq!(
        ingest_bytes(&ctx, &personal, "p.zip", "u")["status"],
        "quarantined"
    );
    assert_eq!(
        ingest_bytes(&ctx, &personal, "p.zip", "u")["status"],
        "rejected"
    );
}

#[test]
fn traversal_unknown_names_and_bombs_are_rejected_and_not_stored() {
    let ctx = context("hostile");
    let manifest = serde_json::to_vec(&words_manifest(true, false, true, false)).unwrap();
    for (name, why) in [
        ("../word-0001.inkml", "path traversal"),
        ("/tmp/word-0001.inkml", "path traversal"),
        ("evil.sh", "unexpected file name"),
    ] {
        let bytes = zip::write(&[
            (name, b"x"),
            ("refs.tsv", b""),
            ("manifest.json", &manifest),
        ]);
        let r = ingest_bytes(&ctx, &bytes, "x.zip", "u");
        assert_eq!(r["status"], "rejected");
        assert!(reasons(&r).contains(why), "{r}");
    }
    // A deflate-style bomb: a tiny archive declaring a huge entry.
    let mut bomb = words_zip(true, false, true, false);
    let end = bomb.len() - 22;
    let start = u32::from_le_bytes(bomb[end + 16..end + 20].try_into().unwrap()) as usize;
    bomb[start + 10] = 8;
    bomb[start + 24..start + 28].copy_from_slice(&u32::MAX.to_le_bytes());
    let r = ingest_bytes(&ctx, &bomb, "bomb.zip", "u");
    assert_eq!(r["status"], "rejected");
    // An oversized upload and an oversized entry.
    let mut small = ctx.clone();
    small.limits.max_zip = 1000;
    let path = ctx.private_root.join("big.zip");
    fs::write(&path, words_zip(true, false, true, false)).unwrap();
    let r = ingest_file(&small, &path, "big.zip", "u");
    assert!(reasons(&r).contains("larger than 1000 bytes"), "{r}");
    let mut tight = ctx.clone();
    tight.limits.max_entry = 100;
    let r = ingest_bytes(&tight, &words_zip(true, false, true, true), "e.zip", "u");
    assert!(reasons(&r).contains("file larger than 100 bytes"), "{r}");
    // Nothing was filed; the log only holds the rejections.
    assert!(!ctx
        .private_root
        .join("captures")
        .read_dir()
        .unwrap()
        .any(|_| true));
    assert!(read_log(&ctx).iter().all(|e| e["status"] == "rejected"));
}

#[test]
fn inconsistent_manifests_are_rejected_with_reasons() {
    let ctx = context("invalid");
    type Change = Box<dyn Fn(&mut Value)>;
    let cases: Vec<(Change, &str)> = vec![
        (Box::new(|m| m["publishable"] = false.into()), "publishable"),
        (
            Box::new(|m| {
                m["contributor"]["uses"] =
                    serde_json::json!({"evaluation": false, "training": true})
            }),
            "contributor",
        ),
        (Box::new(|m| m["version"] = 3.into()), "manifest version"),
        (
            Box::new(|m| m["input"]["method"] = "pen".into()),
            "input method",
        ),
        (
            Box::new(|m| m["samples"][1]["corrected"] = false.into()),
            "corrected",
        ),
        (Box::new(|m| m["run"]["count"] = 3.into()), "run summary"),
        (Box::new(|m| m["extra"] = 1.into()), "manifest fields"),
        (
            Box::new(|m| {
                let mut adapted = m["samples"][0]["reading"].clone();
                adapted["adapter"] = "ab".repeat(32).into();
                adapted["split"] = "test".into();
                m["samples"][0]["adaptedReading"] = adapted;
            }),
            "adapted reading",
        ),
        (
            Box::new(|m| {
                m["samples"][0]["guides"] = serde_json::json!(
                    {"xHeight": 40, "lineHeight": 153.85, "baselineY": 107.7, "unit": "px"})
            }),
            "guides",
        ),
    ];
    for (change, why) in cases {
        let mut m = words_manifest(true, true, true, true);
        change(&mut m);
        let r = ingest_bytes(&ctx, &words_zip_from(&m), "x.zip", "u");
        assert_eq!(r["status"], "rejected", "{why}");
        assert!(reasons(&r).contains(why), "{why}: {r}");
    }
    // The optional paper behind the pad: wrong values, types and combinations.
    for paper in [
        serde_json::json!({"paper": "dots"}),
        serde_json::json!({"paper": 1}),
        serde_json::json!({"paper": null}),
        serde_json::json!({"paper": "grid", "paperSize": 0}),
        serde_json::json!({"paper": "grid", "paperSize": "30"}),
        serde_json::json!({"paper": "grid", "paperSize": 2e4}),
        serde_json::json!({"paper": "none", "paperSize": 30}),
        serde_json::json!({"paperSize": 30}),
        serde_json::json!({"paper": "seyes", "margin": 4}),
        serde_json::json!({"paper": "seyes", "margin": -1}),
        serde_json::json!({"paper": "seyes", "margin": 1.5}),
        serde_json::json!({"paper": "seyes", "margin": "1"}),
        serde_json::json!({"paper": "grid", "paperSize": 30, "margin": 1}),
        serde_json::json!({"margin": 1}),
        serde_json::json!({"paper": "lines", "ruling": "fr-seyes-9"}),
        serde_json::json!({"paper": "none", "ruling": "fr-seyes-2"}),
        serde_json::json!({"ruling": "fr-seyes-2"}),
        serde_json::json!({"paper": "lines", "ruling": 1}),
        serde_json::json!({"paper": "lines", "ruling": null}),
    ] {
        let mut m = words_manifest(true, true, true, true);
        let mut guides = serde_json::json!({"xHeight": 40, "lineHeight": 153.85, "baselineY": 107.7, "unit": "CSS px"});
        guides
            .as_object_mut()
            .unwrap()
            .extend(paper.as_object().unwrap().clone());
        m["samples"][0]["guides"] = guides;
        let r = ingest_bytes(&ctx, &words_zip_from(&m), "x.zip", "u");
        assert_eq!(r["status"], "rejected", "{paper}");
        assert!(reasons(&r).contains("guides"), "{paper}: {r}");
    }
    // A maths manifest whose prompt list hash is not this repository's.
    let mut files = zip::read(&math_v2_zip(), &Default::default()).unwrap();
    let mut m: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
    m["prompts"]["sha256"] = "0".repeat(64).into();
    files.insert("manifest.json".into(), serde_json::to_vec(&m).unwrap());
    let entries: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_slice()))
        .collect();
    let r = ingest_bytes(&ctx, &zip::write(&entries), "m.zip", "u");
    assert!(reasons(&r).contains("sha256"), "{r}");
}

/// ZIPs written by the site's own writer (collection.mjs), as the evaluate
/// page calls it: `node crates/wasm/js/site-capture-zips.mjs` regenerates them.
const SITE_WORDS: &[u8] = include_bytes!("data/site/words-adapted.zip");
const SITE_NUMBERS: &[u8] = include_bytes!("data/site/numbers.zip");

/// The same ZIP with its manifest changed.
fn edited(bytes: &[u8], edit: impl FnOnce(&mut Value)) -> Vec<u8> {
    let files = zip::read(bytes, &zip::Limits::default()).unwrap();
    let mut manifest: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
    edit(&mut manifest);
    let text = serde_json::to_string_pretty(&manifest).unwrap() + "\n";
    let entries: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, data)| {
            let data = if name == "manifest.json" {
                text.as_bytes()
            } else {
                data.as_slice()
            };
            (name.as_str(), data)
        })
        .collect();
    zip::write(&entries)
}

#[test]
fn a_words_session_adapted_to_the_writer_from_the_site_is_accepted() {
    let ctx = context("site-words");
    let r = ingest_bytes(&ctx, SITE_WORDS, "inkcommons-evaluate.zip", "alice");
    assert_eq!(r["status"], "accepted", "{r}");
    assert_eq!(r["kind"], "words");
    assert_eq!(r["samples"], 4);
    assert_eq!(r["run"]["exact"], 3);
    assert_eq!(r["input"], "pen-tablet");
    // Lift points (pressure 0) are left out of the range.
    assert_eq!(r["pressure"]["min"], 0.21);
    assert_eq!(r["pressure"]["max"], 0.66);
    assert!(!r.to_string().contains("Test Writer"));
}

#[test]
fn a_numbers_session_from_the_site_is_accepted() {
    let ctx = context("site-numbers");
    let r = ingest_bytes(&ctx, SITE_NUMBERS, "inkcommons-evaluate.zip", "bob");
    assert_eq!(r["status"], "accepted", "{r}");
    assert_eq!(r["destination"], "captures/2026-01-02-words-numbers");
    assert_eq!(r["samples"], 3);
    assert_eq!(r["input"], "finger");
}

/// Step 1 of the contributor path (docs/data/path-prompts.md), as the
/// site's Evaluate page writes it with `?path=1` (site-capture-zips.mjs): a
/// drawn run of path-v1, in list order, seed 0.
const SITE_PATH: &[u8] = include_bytes!("data/site/path-letters.zip");

#[test]
fn a_contributor_path_step_from_the_site_is_accepted() {
    let ctx = context("site-path");
    let r = ingest_bytes(&ctx, SITE_PATH, "inkcommons-evaluate.zip", "carol");
    assert_eq!(r["status"], "accepted", "{r}");
    assert_eq!(r["kind"], "words");
    assert_eq!(r["set"], "path-letters");
    assert_eq!(r["samples"], 3);
    let files = zip::read(SITE_PATH, &zip::Limits::default()).unwrap();
    let manifest: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
    let list = inkcommons_eval::path_prompts::repository();
    assert_eq!(
        inkcommons_eval::path_prompts::check_draw(&manifest, &list),
        Ok(1)
    );
}

#[test]
fn site_fields_are_checked_as_collection_mjs_checks_them() {
    type Edit = fn(&mut Value);
    let cases: [(&str, Edit, &str); 14] = [
        (
            "pressure",
            |m| m["samples"][0]["pressure"]["max"] = 0.7.into(),
            "pressure",
        ),
        (
            "pressure keys",
            |m| m["samples"][0]["pressure"]["mean"] = 0.5.into(),
            "pressure",
        ),
        // The earlier definition, lift points included, still reads.
        ("draw pool", |m| m["draw"]["pool"] = "Pool".into(), "draw"),
        (
            "draw hash",
            |m| m["draw"]["sha256"] = "AB".repeat(32).into(),
            "draw",
        ),
        (
            "draw seed",
            |m| m["draw"]["seed"] = (1u64 << 32).into(),
            "draw",
        ),
        ("draw ids", |m| m["draw"]["ids"][1] = "w001".into(), "draw"),
        (
            "drawn id",
            |m| m["samples"][0]["promptId"] = "w099".into(),
            "drawn prompt",
        ),
        (
            "drawn fields",
            |m| {
                m["samples"][0].as_object_mut().unwrap().remove("category");
            },
            "drawn prompt",
        ),
        (
            "drawn category",
            |m| m["samples"][0]["category"] = "numbers".into(),
            "drawn prompt",
        ),
        (
            "drawn type",
            |m| m["samples"][0]["outputType"] = "number".into(),
            "drawn prompt",
        ),
        (
            "repeated",
            |m| m["samples"][1]["promptId"] = "w001".into(),
            "repeated",
        ),
        (
            "categories",
            |m| m["run"]["categories"]["words"]["count"] = 3.into(),
            "run categories",
        ),
        (
            "decoding",
            |m| m["samples"][0]["reading"]["decoding"]["lm path"] = "x".into(),
            "reading",
        ),
        (
            "time",
            |m| m["run"]["at"] = "2026-13-19T10:00:00.000Z".into(),
            "run summary",
        ),
    ];
    for (name, edit, reason) in cases {
        let ctx = context("site-bad");
        let r = ingest_bytes(&ctx, &edited(SITE_WORDS, edit), "a.zip", "bob");
        assert_eq!(r["status"], "rejected", "{name}: {r}");
        assert!(reasons(&r).contains(reason), "{name}: {r}");
    }
    // A draw in a version 1 manifest, or drawn prompts without a draw.
    let ctx = context("site-v1");
    let r = ingest_bytes(
        &ctx,
        &edited(SITE_WORDS, |m| {
            m.as_object_mut().unwrap().remove("draw");
        }),
        "a.zip",
        "bob",
    );
    assert!(reasons(&r).contains("drawn prompt"), "{r}");
    // Pressure with lift points, as written before they were left out.
    let ctx = context("site-lifts");
    let r = ingest_bytes(
        &ctx,
        &edited(SITE_WORDS, |m| {
            for s in m["samples"].as_array_mut().unwrap() {
                s["pressure"]["min"] = 0.into();
            }
        }),
        "a.zip",
        "bob",
    );
    assert_eq!(r["status"], "accepted", "{r}");
}

#[test]
fn maths_pressure_is_checked_against_the_ink() {
    let files = zip::read(&math_v2_zip(), &zip::Limits::default()).unwrap();
    let ink = std::str::from_utf8(&files["formula-0001.inkml"]).unwrap();
    let (min, max) = inkcommons_inkml::read(ink)
        .unwrap()
        .ink
        .pressure_range()
        .unwrap();
    let with = |min: f32, max: f32| {
        edited(&math_v2_zip(), |m| {
            m["samples"][0]["pressure"] = serde_json::json!({"min": min, "max": max});
        })
    };
    let r = ingest_bytes(&context("math-pressure"), &with(min, max), "a.zip", "bob");
    assert_eq!(r["status"], "accepted", "{r}");
    let r = ingest_bytes(
        &context("math-pressure-bad"),
        &with(min, max + 0.25),
        "a.zip",
        "bob",
    );
    assert!(reasons(&r).contains("pressure"), "{r}");
}

#[test]
fn maths_sessions_of_the_evaluate_list_go_to_their_own_split() {
    let ctx = context("math-eval");
    let r = ingest_bytes(
        &ctx,
        &math_eval_zip(),
        "inkcommons-evaluate-math.zip",
        "alice",
    );
    assert_eq!(r["status"], "accepted", "{r}");
    assert_eq!(r["kind"], "math");
    assert_eq!(r["list"], "math-eval-v1");
    // Never test or valid: prompts seen on the Evaluate page stay apart.
    assert_eq!(r["split"], "eval-extra");
    assert_eq!(r["input"], "finger");
    assert_eq!(r["destination"], "captures/2026-01-02-math-eval-v1");
    // An evaluate list that claims a capture list's prompt, an unknown
    // version or another list's hash is rejected.
    type Edit = fn(&mut Value);
    let cases: [(&str, Edit, &str); 3] = [
        (
            "prompt",
            |m| m["samples"][0]["prompt"] = "d13".into(),
            "not in list",
        ),
        (
            "version",
            |m| m["prompts"]["version"] = 2.into(),
            "prompt list",
        ),
        (
            "hash",
            |m| m["prompts"]["sha256"] = "0".repeat(64).into(),
            "sha256",
        ),
    ];
    for (name, edit, reason) in cases {
        let r = ingest_bytes(
            &context("math-eval-bad"),
            &edited(&math_eval_zip(), edit),
            "a.zip",
            "bob",
        );
        assert_eq!(r["status"], "rejected", "{name}: {r}");
        assert!(reasons(&r).contains(reason), "{name}: {r}");
    }
}

/// What the Evaluate page's maths model read, as the page writes it: the
/// first formula exact, the second with one token wrong, the third with no
/// reading (older ZIPs have none at all).
fn with_readings(m: &mut Value) {
    let reading = |latex: &str, errors: u64, ter: f64| {
        json!({
            "latex": latex, "errors": errors, "ter": ter, "exact": errors == 0,
            "model": {"id": "InkCommons/inkcommons-recognition-preview",
                      "revision": "28e3724d979ec36786a3932243dabdf2bb0dfc29"},
            "outputType": "formula",
            "decoding": {"maxCandidates": 5, "latexPrior": true, "priorWeight": 0.25},
        })
    };
    m["samples"][0]["reading"] = reading("2 y + 5 \\leq 1 3", 0, 0.0);
    m["samples"][1]["reading"] = reading("\\sqrt { 1 2 } = 2 \\sqrt { 8 }", 1, 1.0 / 11.0);
}

#[test]
fn maths_readings_from_the_evaluate_page_are_checked() {
    let ctx = context("math-reading");
    let r = ingest_bytes(
        &ctx,
        &edited(&math_eval_zip(), with_readings),
        "inkcommons-evaluate-maths.zip",
        "alice",
    );
    assert_eq!(r["status"], "accepted", "{r}");
    assert_eq!(r["split"], "eval-extra");
    let consent = fs::read_to_string(
        ctx.private_root
            .join("captures/2026-01-02-math-eval-v1/CONSENT.md"),
    )
    .unwrap();
    assert!(
        consent.contains("- Model readings: 2 of 3 formulas, 1 exact (LaTeX tokens)."),
        "{consent}"
    );
    // A reading whose counts do not match its tokens, without the LaTeX
    // prior setting, or of another output type is rejected.
    type Edit = fn(&mut Value);
    let cases: [(&str, Edit); 4] = [
        ("errors", |m| {
            with_readings(m);
            m["samples"][1]["reading"]["errors"] = 0.into();
        }),
        ("exact", |m| {
            with_readings(m);
            m["samples"][0]["reading"]["exact"] = false.into();
        }),
        ("prior", |m| {
            with_readings(m);
            m["samples"][0]["reading"]["decoding"]
                .as_object_mut()
                .unwrap()
                .remove("latexPrior");
        }),
        ("type", |m| {
            with_readings(m);
            m["samples"][0]["reading"]["outputType"] = "text".into();
        }),
    ];
    for (name, edit) in cases {
        let r = ingest_bytes(
            &context("math-reading-bad"),
            &edited(&math_eval_zip(), edit),
            "a.zip",
            "bob",
        );
        assert_eq!(r["status"], "rejected", "{name}: {r}");
        assert!(reasons(&r).contains("maths reading"), "{name}: {r}");
    }
}

#[test]
fn multiline_zips_are_filed_for_evaluation_with_their_prompt_splits() {
    let ctx = context("multiline");
    let r = ingest_bytes(
        &ctx,
        &multiline_fr_zip(),
        "inkcommons-multiline-capture.zip",
        "alice",
    );
    assert_eq!(r["status"], "accepted", "{r}");
    assert_eq!(r["kind"], "multiline");
    assert_eq!(r["list"], "multiline-v1");
    // Any sample on a test prompt makes the capture a test capture.
    assert_eq!(r["split"], "test");
    assert_eq!(r["destination"], "captures/2026-01-02-multiline-v1");
    assert_eq!(r["corpus"]["multiline_corpus"], "skipped");
    let consent = fs::read_to_string(
        ctx.private_root
            .join("captures/2026-01-02-multiline-v1/CONSENT.md"),
    )
    .unwrap();
    assert!(consent.contains("# Multi-line capture"), "{consent}");
    assert!(
        consent.contains("3 texts") && consent.contains("1 on test prompts"),
        "{consent}"
    );
    assert!(consent.contains("Evaluation only"), "{consent}");
    let r = ingest_bytes(&ctx, &multiline_unlicensed_zip(), "m.zip", "alice");
    assert_eq!(r["status"], "quarantined", "{r}");
    assert!(reasons(&r).contains("without the CC BY 4.0 licence"));
}

#[test]
fn multiline_zips_are_checked_against_the_prompt_list() {
    type Edit = fn(&mut Value);
    let cases: [(&str, Edit); 7] = [
        ("text differs", |m| {
            m["samples"][0]["text"] = json!("Le jardin dort. La pluie tombe.")
        }),
        ("line count", |m| m["samples"][0]["lines"] = json!(3)),
        ("line count", |m| m["samples"][2]["lines"] = json!(2)),
        ("lang", |m| m["samples"][0]["lang"] = json!("en")),
        ("lang", |m| m["samples"][0]["prompt"] = json!("p17")),
        ("sha256", |m| m["prompts"]["sha256"] = json!("0".repeat(64))),
        ("strokeLines", |m| {
            m["samples"][0]["strokeLines"][1] = json!([0])
        }),
    ];
    for (n, (why, edit)) in cases.into_iter().enumerate() {
        let r = ingest_bytes(
            &context(&format!("multiline-bad-{n}")),
            &edited(&multiline_fr_zip(), edit),
            "m.zip",
            "bob",
        );
        assert_eq!(r["status"], "rejected", "{why}: {r}");
        assert!(reasons(&r).contains(why), "{why}: {r}");
    }
    // A multi-line kind is not a maths ZIP, and the reverse.
    let r = ingest_bytes(
        &context("multiline-kind"),
        &edited(&multiline_fr_zip(), |m| m["kind"] = json!("math")),
        "m.zip",
        "bob",
    );
    assert_eq!(r["status"], "rejected", "{r}");
}

#[test]
fn a_multiline_zip_is_copied_to_its_own_raw_folder() {
    let ctx0 = context("multiline-feed");
    let checkout = ctx0.private_root.join("checkout");
    fs::create_dir_all(checkout.join("crates/corpora")).unwrap();
    fs::write(
        checkout.join(".gitignore"),
        "/data/raw/\n/data/generated/\n",
    )
    .unwrap();
    let git = std::process::Command::new("git")
        .arg("init")
        .arg("-q")
        .arg(&checkout)
        .status();
    if !git.is_ok_and(|s| s.success()) {
        return; // No git on this machine: nothing to check.
    }
    let mut ctx = ctx0.clone();
    ctx.private_root = ctx0.private_root.join("private");
    ctx.checkout = Some(checkout.clone());
    ctx.rebuild_math = false;
    let r = ingest_bytes(&ctx, &multiline_fr_zip(), "m.zip", "alice");
    assert_eq!(r["corpus"]["multiline_corpus"], "raw", "{r}");
    assert_eq!(r["corpus"]["raw"], "copied", "{r}");
    let sum = r["sha256"].as_str().unwrap();
    let copy = checkout.join(format!(
        "data/raw/inkcommons-volunteer-multiline/{}.zip",
        &sum[..16]
    ));
    assert_eq!(fs::read(copy).unwrap(), multiline_fr_zip());
    assert!(!checkout.join("data/raw/inkcommons-volunteer-math").exists());
}

/// The French multi-line ZIP with writing times on its first sample, and
/// the InkML start timestamp `stamp` (none when empty).
fn multiline_with_times(start: &str, end: Option<&str>, stamp: &str) -> Vec<u8> {
    let files = zip::read(&multiline_fr_zip(), &zip::Limits::default()).unwrap();
    let mut m: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
    m["samples"][0]["startedAt"] = json!(start);
    if let Some(end) = end {
        m["samples"][0]["endedAt"] = json!(end);
    }
    let m = serde_json::to_string_pretty(&m).unwrap() + "\n";
    let ink = String::from_utf8(files["lines-0001.inkml"].clone()).unwrap();
    let ink = if stamp.is_empty() {
        ink
    } else {
        ink.replace(
            "    </traceFormat>\n  </context>",
            &format!("    </traceFormat>\n    <timestamp xml:id=\"start\" timeString=\"{stamp}\"/>\n  </context>"),
        )
    };
    zip::write(&[
        ("lines-0001.inkml", ink.as_bytes()),
        ("lines-0002.inkml", files["lines-0002.inkml"].as_slice()),
        ("lines-0003.inkml", files["lines-0003.inkml"].as_slice()),
        ("refs.tsv", files["refs.tsv"].as_slice()),
        ("manifest.json", m.as_bytes()),
    ])
}

#[test]
fn multiline_writing_times_are_optional_and_checked() {
    const START: &str = "2026-12-19T10:15:02.125Z";
    const END: &str = "2026-12-19T10:15:09.900Z";
    let r = ingest_bytes(
        &context("multiline-times"),
        &multiline_with_times(START, Some(END), START),
        "m.zip",
        "bob",
    );
    assert_eq!(r["status"], "accepted", "{r}");
    for (n, (zip, why)) in [
        (multiline_with_times(START, None, START), "both or neither"),
        (
            multiline_with_times(END, Some(START), END),
            "before startedAt",
        ),
        (multiline_with_times(START, Some(END), ""), "no timestamp"),
        (
            multiline_with_times(START, Some(END), END),
            "timestamp differs",
        ),
        (
            multiline_with_times("2026-12-19T10:15:02Z", Some(END), "2026-12-19T10:15:02Z"),
            "ISO 8601",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let r = ingest_bytes(
            &context(&format!("multiline-times-{n}")),
            &zip,
            "m.zip",
            "bob",
        );
        assert_eq!(r["status"], "rejected", "{why}: {r}");
        assert!(reasons(&r).contains(why), "{why}: {r}");
    }
}

#[test]
fn held_out_line_zips_are_filed_privately_by_split() {
    let ctx = context("line");
    let r = ingest_bytes(
        &ctx,
        &line_zip("dev", &["h01", "h49", "h66"], false),
        "inkcommons-line-heldout-capture.zip",
        "alice",
    );
    assert_eq!(r["status"], "accepted", "{r}");
    assert_eq!(r["kind"], "line");
    assert_eq!(r["list"], "line-heldout-v1");
    assert_eq!(r["split"], "valid");
    assert_eq!(r["destination"], "captures/2026-01-02-line-heldout-v1");
    // No corpus: held-out lines stay private.
    assert!(r["corpus"].is_null(), "{r}");
    let consent = fs::read_to_string(
        ctx.private_root
            .join("captures/2026-01-02-line-heldout-v1/CONSENT.md"),
    )
    .unwrap();
    assert!(consent.contains("# Held-out line capture"), "{consent}");
    assert!(
        consent.contains("3 lines") && consent.contains("(split dev)"),
        "{consent}"
    );
    let r = ingest_bytes(&ctx, &line_zip("test", &["h09"], false), "l.zip", "alice");
    assert_eq!(r["status"], "accepted", "{r}");
    assert_eq!(r["split"], "test");
}

#[test]
fn held_out_line_zips_are_checked_against_the_prompt_list() {
    type Edit = fn(&mut Value);
    let cases: [(&str, Edit); 7] = [
        ("text, category or outputType", |m| {
            m["samples"][0]["text"] = json!("b  d")
        }),
        ("text, category or outputType", |m| {
            m["samples"][1]["outputType"] = json!("text")
        }),
        ("text, category or outputType", |m| {
            m["samples"][0]["category"] = json!("words")
        }),
        ("not a test prompt", |m| m["split"] = json!("test")),
        ("lang", |m| m["samples"][0]["lang"] = json!("en")),
        ("sha256", |m| m["prompts"]["sha256"] = json!("0".repeat(64))),
        ("not in the list", |m| {
            m["samples"][0]["prompt"] = json!("h99")
        }),
    ];
    for (n, (why, edit)) in cases.into_iter().enumerate() {
        let r = ingest_bytes(
            &context(&format!("line-bad-{n}")),
            &edited(&line_zip("dev", &["h01", "h49"], false), edit),
            "l.zip",
            "bob",
        );
        assert_eq!(r["status"], "rejected", "{why}: {r}");
        assert!(reasons(&r).contains(why), "{why}: {r}");
    }
}

#[test]
fn list_four_captures_are_test_with_any_test_prompt_else_dev() {
    // u01 to u20 are dev prompts, u21 to u60 test prompts.
    for (prompts, split) in [
        (["u20", "u58", "u60"], "test"),
        (["u01", "u02", "u03"], "valid"),
    ] {
        let ctx = context(&format!("math-v4-{split}"));
        let r = ingest_bytes(&ctx, &math_v4_zip(prompts), "set4.zip", "alice");
        assert_eq!(r["status"], "accepted", "{r}");
        assert_eq!(r["list"], "math-v4");
        assert_eq!(r["split"], split, "{prompts:?}");
    }
    // A list 4 prompt in another list, and the reverse, are rejected.
    let r = ingest_bytes(
        &context("math-v4-bad"),
        &edited(&math_v4_zip(["u20", "u58", "u60"]), |m| {
            m["samples"][0]["prompt"] = "e03".into()
        }),
        "a.zip",
        "bob",
    );
    assert_eq!(r["status"], "rejected", "{r}");
}

#[test]
fn diagnostic_list_captures_route_per_prompt_and_read_dev_samples_only() {
    // g01 to g03 are dev prompts; g04, g05 test.
    let ctx = context("math-v5");
    let r = ingest_bytes(
        &ctx,
        &math_list_zip(5, ["g01", "g04", "g05"]),
        "set5.zip",
        "alice",
    );
    assert_eq!(r["status"], "accepted", "{r}");
    assert_eq!(r["list"], "math-v5");
    assert_eq!(r["split"], "test");
    let id = r["destination"]
        .as_str()
        .unwrap()
        .trim_start_matches("captures/");
    let l = inkcommons_inbox::store::open(&ctx, id).unwrap();
    assert!(inkcommons_inbox::registry::diagnostic(&l.capture));
    let readable: Vec<_> = l
        .capture
        .samples
        .iter()
        .filter(|s| inkcommons_inbox::registry::page_readable(&l.capture, s))
        .map(|s| s.prompt.as_str())
        .collect();
    assert_eq!(readable, ["g01"]);
}

#[test]
fn list_six_captures_are_test_read_once_and_never_on_the_page() {
    // Every prompt of list 6 (M8.17) is a test prompt.
    let ctx = context("math-v6");
    let r = ingest_bytes(
        &ctx,
        &math_list_zip(6, ["h01", "h17", "h40"]),
        "set6.zip",
        "alice",
    );
    assert_eq!(r["status"], "accepted", "{r}");
    assert_eq!(r["list"], "math-v6");
    assert_eq!(r["split"], "test");
    let id = r["destination"]
        .as_str()
        .unwrap()
        .trim_start_matches("captures/");
    let l = inkcommons_inbox::store::open(&ctx, id).unwrap();
    assert!(inkcommons_inbox::registry::test_list(&l.capture));
    assert!(!inkcommons_inbox::registry::diagnostic(&l.capture));
    assert!(l.capture.samples.iter().all(|s| s.split == Some("test")));
}

#[test]
fn list_seven_captures_are_dev_read_once_and_never_on_the_page() {
    // Every prompt of list 7 (M8.18d) is a dev prompt; a part of the list
    // (here prompts of parts 1, 3 and 6) is a capture of its own.
    let ctx = context("math-v7");
    let r = ingest_bytes(
        &ctx,
        &math_list_zip(7, ["i001", "i123", "i300"]),
        "set7-part1.zip",
        "alice",
    );
    assert_eq!(r["status"], "accepted", "{r}");
    assert_eq!(r["list"], "math-v7");
    assert_eq!(r["split"], "valid");
    let id = r["destination"]
        .as_str()
        .unwrap()
        .trim_start_matches("captures/");
    let l = inkcommons_inbox::store::open(&ctx, id).unwrap();
    assert!(!inkcommons_inbox::registry::test_list(&l.capture));
    assert!(inkcommons_inbox::registry::read_once_dev(&l.capture));
    assert_eq!(inkcommons_inbox::registry::eval_splits(&l.capture), ["dev"]);
    assert!(l.capture.samples.iter().all(|s| s.split == Some("valid")));
}

#[test]
fn session_zips_file_each_run_as_its_own_capture_linked_by_the_session() {
    let ctx = context("session");
    let r = ingest_bytes(&ctx, &session_zip(), "inkcommons-session.zip", "alice");
    assert_eq!(r["status"], "session", "{r}");
    assert_eq!(r["session"], "5e55104cafe00001");
    assert_eq!(r["removed"], json!({"runs": 1, "samples": 3}));
    let runs = r["runs"].as_array().unwrap();
    let kinds: Vec<&str> = runs.iter().map(|r| r["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["words", "math", "multiline"]);
    assert!(runs.iter().all(|r| r["status"] == "accepted"), "{r}");
    // One line per run, then the session line; only the runs count as captures.
    let log = read_log(&ctx);
    assert_eq!(log.len(), 4);
    assert_eq!(log[3]["status"], "session");
    assert_eq!(log[1]["kind"], "math");
    assert_eq!(log[1]["split"], "valid");
    // The multi-line run keeps its rules: p09 is a test prompt.
    assert_eq!(log[2]["kind"], "multiline");
    assert_eq!(log[2]["split"], "test");
    assert_eq!(log[2]["uses"]["training"], false);
    assert_eq!(log[0]["session"]["index"], 1);
    assert_eq!(recent(&ctx, 10)["samples_accepted"]["zips"]["accepted"], 3);
    for (i, run) in runs.iter().enumerate() {
        let dir = ctx.private_root.join(run["destination"].as_str().unwrap());
        let link: Value =
            serde_json::from_slice(&fs::read(dir.join("SESSION.json")).unwrap()).unwrap();
        assert_eq!(link["session"], "5e55104cafe00001");
        assert_eq!(link["index"], i + 1);
        assert_eq!(link["runs"], 3);
        assert_eq!(link["removed"], if i == 0 { 1 } else { 0 });
        assert_eq!(link["source"]["sha256"], r["sha256"]);
        let zip_name = format!("session-5e55104cafe00001-run-0{}.zip", i + 1);
        assert!(dir.join(&zip_name).is_file(), "{zip_name}");
        let consent = fs::read_to_string(dir.join("CONSENT.md")).unwrap();
        assert!(
            consent.contains(&format!("Session 5e55104cafe00001: run {} of 3", i + 1)),
            "{consent}"
        );
    }
    // The same session again is a duplicate; nothing more is filed.
    let again = ingest_bytes(&ctx, &session_zip(), "again.zip", "alice");
    assert_eq!(again["status"], "rejected");
    assert!(reasons(&again).contains("duplicate"), "{again}");
}

#[test]
fn a_session_is_checked_whole_before_any_run_is_filed() {
    let ctx = context("session-bad");
    // A run restating the licence, a run whose ink does not match its manifest.
    type Edit = fn(&mut Value, &mut Value);
    let cases: [(&str, Edit); 3] = [
        ("belongs to the session manifest", |_, run| {
            run["licence"] = json!({"id": "CC-BY-4.0"})
        }),
        ("run-03: invalid capture", |_, run| {
            run["samples"][0]["text"] = json!("Autre texte.")
        }),
        ("invalid session", |s, _| {
            s["runs"][2]["kind"] = json!("math")
        }),
    ];
    for (why, edit) in cases {
        let r = ingest_bytes(&ctx, &session_zip_with(edit), "s.zip", "alice");
        assert_eq!(r["status"], "rejected", "{why}: {r}");
        assert!(reasons(&r).contains(why), "{why}: {r}");
    }
    assert!(
        fs::read_dir(ctx.private_root.join("captures")).map_or(true, |mut d| d.next().is_none())
    );
    // Without the licence, every run is a personal export: quarantined, per run.
    let r = ingest_bytes(
        &ctx,
        &session_zip_with(|s, _| {
            s["licence"]["accepted"] = json!(false);
            s["publishable"] = json!(false);
        }),
        "s.zip",
        "alice",
    );
    assert_eq!(r["status"], "session", "{r}");
    assert!(
        r["runs"]
            .as_array()
            .unwrap()
            .iter()
            .all(|run| run["status"] == "quarantined"),
        "{r}"
    );
}

/// A pen tablet whose driver sends mouse events: the manifest keeps the
/// browser's `mouse`, the method the writer chose is kept, and the strokes
/// with a pen's pressure are counted as pen strokes reported as mouse.
#[test]
fn mouse_strokes_with_pen_pressure_count_as_pen() {
    let ctx = context("pen-as-mouse");
    let mut m = words_manifest(true, false, true, false);
    m["input"] = json!({"method": "pen-tablet", "guessed": "pen-tablet"});
    m["device"] = json!("computer");
    m["samples"][0]["pointerTypes"] = json!(["mouse", "pen"]);
    m["samples"][1]["pointerTypes"] = json!(["mouse"]);
    let r = ingest_bytes(&ctx, &words_zip_from(&m), "inkcommons-capture.zip", "alice");
    assert_eq!(r["status"], "accepted", "{r}");
    assert_eq!(r["input"], "pen-tablet");
    assert_eq!(r["guessed"], "pen-tablet");
    // The synthetic ink has pressures 0.25 and 0.5: a pen, not a mouse.
    assert_eq!(r["pen_as_mouse_strokes"], 2);
    // The ZIP is filed as uploaded: raw pointer types and method unchanged.
    let zip_bytes = words_zip_from(&m);
    let dir = ctx.private_root.join(r["destination"].as_str().unwrap());
    let filed = fs::read(dir.join("inkcommons-capture.zip")).unwrap();
    assert_eq!(filed, zip_bytes);
    let manifest: Value = serde_json::from_slice(
        &zip::read(&filed, &zip::Limits::default()).unwrap()["manifest.json"],
    )
    .unwrap();
    assert_eq!(
        manifest["samples"][0]["pointerTypes"],
        json!(["mouse", "pen"])
    );
    assert_eq!(manifest["input"]["method"], "pen-tablet");
}
