//! Page language (`lang`), the handwritten model (`model_shown`) and decimal
//! separators in capture ZIPs (docs/data/math-capture.md,
//! docs/data/contribution-protocol.md). Synthetic ink only.
mod common;

use common::*;
use inkcommons_inbox::ingest::ingest_bytes;
use inkcommons_inbox::zip;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;

const SITE_NUMBERS: &[u8] = include_bytes!("data/site/numbers.zip");

fn reasons(report: &Value) -> String {
    report["reasons"].to_string()
}

/// The files of a ZIP, edited, written back.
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

/// The Evaluate maths session with its first formula written as prompt e13
/// (`4^{-1} = 0.25`) in the form `latex`, with extra sample fields.
fn math_decimal_zip(latex: &str, extra: Value) -> Vec<u8> {
    let old = r"2 y + 5 \leq 1 3";
    rezip(&math_eval_zip(), |files| {
        replace(
            files,
            "refs.tsv",
            &format!("e03\t{old}"),
            &format!("e13\t{latex}"),
        );
        replace(
            files,
            "formula-0001.inkml",
            &format!(">{old}<"),
            &format!(">{latex}<"),
        );
        replace(files, "formula-0001.inkml", ">e03<", ">e13<");
        manifest(files, |m| {
            m["samples"][0]["prompt"] = json!("e13");
            m["samples"][0]["latex"] = json!(latex);
            for (k, v) in extra.as_object().unwrap() {
                m["samples"][0][k] = v.clone();
            }
        });
    })
}

const PROMPT: &str = "4 ^ { - 1 } = 0 . 2 5";
const FRENCH: &str = "4 ^ { - 1 } = 0 , 2 5";

#[test]
fn maths_decimals_follow_the_page_language() {
    for (latex, extra) in [
        (PROMPT, json!({})),
        (FRENCH, json!({})),
        (PROMPT, json!({"lang": "en", "model_shown": false})),
        (FRENCH, json!({"lang": "fr", "model_shown": true})),
    ] {
        let ctx = context("math-decimals");
        let r = ingest_bytes(&ctx, &math_decimal_zip(latex, extra.clone()), "m.zip", "u");
        assert_eq!(r["status"], "accepted", "{extra}: {r}");
        assert_eq!(r["split"], "eval-extra");
    }
    for (latex, extra, why) in [
        (PROMPT, json!({"lang": "fr"}), "decimal separator"),
        (FRENCH, json!({"lang": "en"}), "decimal separator"),
        (
            "4 ^ { - 1 } = 0 { , } 2 5",
            json!({}),
            "differs from the prompt list",
        ),
        (PROMPT, json!({"lang": "und"}), "lang"),
        (PROMPT, json!({"lang": 1}), "lang"),
        (PROMPT, json!({"model_shown": "no"}), "model_shown"),
        (PROMPT, json!({"model_shown": null}), "model_shown"),
        (PROMPT, json!({"modelShown": true}), "sample 1"),
    ] {
        let ctx = context("math-decimals-bad");
        let r = ingest_bytes(&ctx, &math_decimal_zip(latex, extra.clone()), "m.zip", "u");
        assert_eq!(r["status"], "rejected", "{extra}: {r}");
        assert!(reasons(&r).contains(why), "{extra}: {r}");
    }
}

#[test]
fn numbers_keep_their_separator_and_record_the_page_language() {
    let ctx = context("numbers-lang");
    let r = ingest_bytes(&ctx, SITE_NUMBERS, "inkcommons-evaluate.zip", "bob");
    assert_eq!(r["status"], "accepted", "{r}");
    let index = fs::read_to_string(ctx.words_index()).unwrap();
    let rows: Vec<Value> = index
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(rows[1]["text"], "3,14");
    assert!(rows.iter().all(|r| r["lang"] == "fr"), "{index}");
    // The same number shown on an English page, with a point, and a sample
    // without `lang` (older ZIPs): both accepted, text as written.
    let english = rezip(SITE_NUMBERS, |files| {
        replace(files, "refs.tsv", "word-0002\t3,14", "word-0002\t3.14");
        replace(files, "word-0002.inkml", ">3,14<", ">3.14<");
        manifest(files, |m| {
            let s = &mut m["samples"][1];
            s["prompt"] = json!("3.14");
            s["lang"] = json!("en");
            s["reading"]["text"] = json!("3.14");
            m["samples"][0].as_object_mut().unwrap().remove("lang");
        });
    });
    let ctx = context("numbers-en");
    let r = ingest_bytes(&ctx, &english, "inkcommons-evaluate.zip", "bob");
    assert_eq!(r["status"], "accepted", "{r}");
    let index = fs::read_to_string(ctx.words_index()).unwrap();
    let rows: Vec<Value> = index
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(rows[0]["lang"], Value::Null);
    assert_eq!(rows[1]["text"], "3.14");
    assert_eq!(rows[1]["lang"], "en");
    for bad in [
        json!("FR"),
        json!("und"),
        json!(""),
        json!(null),
        json!(["fr"]),
    ] {
        let zip = rezip(SITE_NUMBERS, |files| {
            manifest(files, |m| m["samples"][0]["lang"] = bad.clone())
        });
        let r = ingest_bytes(&context("numbers-bad"), &zip, "a.zip", "bob");
        assert_eq!(r["status"], "rejected", "{bad}: {r}");
        assert!(reasons(&r).contains("lang"), "{bad}: {r}");
    }
    // Words manifests take no `model_shown`.
    let zip = rezip(SITE_NUMBERS, |files| {
        manifest(files, |m| m["samples"][0]["model_shown"] = json!(true))
    });
    let r = ingest_bytes(&context("numbers-shown"), &zip, "a.zip", "bob");
    assert_eq!(r["status"], "rejected", "{r}");
}
