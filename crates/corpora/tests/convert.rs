use inkcommons_inkml::profile;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(format: &str, dataset: &str, input: &str, out: &Path, args: &[&str]) -> Result<(), String> {
    let output = Command::new(env!("CARGO_BIN_EXE_inkcorpus"))
        .args([
            "convert",
            "--format",
            format,
            "--dataset",
            dataset,
            "--input",
            input,
            "--out",
        ])
        .arg(out)
        .args(args)
        .output()
        .unwrap();
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8(output.stderr).unwrap())
    }
}

fn output(name: &str) -> PathBuf {
    Path::new("../../data/generated").join(format!("corpora-{}-{name}", std::process::id()))
}

#[test]
fn gate_precedes_input_and_output_and_only_bundled_fixtures_are_exempt() {
    let out = output("gate");
    for id in ["unregistered", "fixture-unipen"] {
        let err = run("unipen", id, "does-not-exist", &out, &[]).unwrap_err();
        assert!(err.contains("not approved"), "{err}");
    }
    for (id, input) in [
        ("unipen", "tests/data/unipen"),
        ("fixture-unipen", "tests/data/iam-ondb"),
    ] {
        assert!(run("unipen", id, input, &out, &["--test-fixtures"]).is_err());
    }
    assert!(!out.exists());
}

#[test]
fn invalid_language_aborts_without_leaving_a_partial_corpus() {
    let out = output("invalid-tag");
    let err = run(
        "iam-ondb",
        "fixture-iam-ondb",
        "tests/data/iam-ondb",
        &out,
        &["--test-fixtures", "--language", "en_US"],
    )
    .unwrap_err();
    assert!(err.contains("InvalidProfile"), "{err}");
    assert!(!out.exists());
}

fn convert(format: &str, official: bool) -> BTreeMap<String, String> {
    let out = output(&format!("{format}-{official}"));
    let mut args = vec!["--test-fixtures"];
    if official {
        args.push("--official-splits");
    }
    let convert = || {
        run(
            format,
            &format!("fixture-{format}"),
            &format!("tests/data/{format}"),
            &out,
            &args,
        )
    };
    convert().unwrap();
    assert!(
        convert().is_err(),
        "must not overwrite a previous conversion"
    );
    let mut files = BTreeMap::new();
    let mut load = |name: &str| {
        let data = fs::read_to_string(out.join(name)).unwrap();
        assert!(!["invented-", "imagined-", "z99-"]
            .iter()
            .any(|id| data.contains(id)));
        files.insert(name.to_owned(), data.clone());
        data
    };
    let m: Value = serde_json::from_str(&load("manifest.json")).unwrap();
    assert_eq!(m["version"], 1);
    assert_eq!(m["sources"][0]["synthetic"], true);
    assert_eq!(m["hands"].as_object().unwrap().len(), 2);
    assert_eq!(m["config"]["split_seed"].is_null(), official);
    assert_eq!(m["inputs_sha256"].as_str().unwrap().len(), 64);
    let mut ids = BTreeSet::new();
    for (group, count) in m["counts"].as_object().unwrap() {
        let (split, lang) = group.split_once('/').unwrap();
        let index = load(&format!("{group}/index.jsonl"));
        assert_eq!(index.lines().count(), count.as_u64().unwrap() as usize);
        for line in index.lines() {
            let row: Value = serde_json::from_str(line).unwrap();
            let id = row["id"].as_u64().unwrap();
            assert!(ids.insert(id));
            assert_eq!(row["reference_version"], 1);
            let name = row["path"].as_str().unwrap();
            assert_eq!(name, format!("{group}/00000/{id:08}.inkml"));
            let xml = load(name);
            let (doc, p) = profile::read(&xml).unwrap();
            assert_eq!(inkcommons_inkml::read(&xml).unwrap(), doc);
            let hand = p.hand.unwrap();
            assert_eq!(m["hands"][&hand], split);
            assert_eq!(row["writer"], hand);
            assert_eq!(row["hand"], hand);
            assert_eq!(p.language.as_deref(), Some(lang));
            assert!(p.truth_spans.is_empty() && p.recognition.is_none());
            let source: Value = serde_json::from_str(&p.source.unwrap()).unwrap();
            assert_eq!(source["unit"], row["unit"]);
            assert_eq!(source["writer"], hand);
            let points = &doc.ink.strokes[0].points;
            assert_eq!(points[0].t, Some(0.));
            match p.truth.unwrap().as_str() {
                "i&" | "i" => {
                    assert_eq!(source["y_axis"], "up");
                    assert_eq!(source["capture"]["x_dim"], 300.);
                    assert_eq!(source["capture"]["y_dim"], 200.);
                    assert_eq!(doc.ink.strokes.len(), 2);
                    assert_eq!(doc.ink.point_count(), 3);
                    assert_eq!(
                        (points[0].x, points[0].y, points[0].pressure),
                        (1., 4., Some(0.125))
                    );
                    assert_eq!(points[1].t, Some(8.));
                    assert_eq!(doc.ink.strokes[1].points[0].t, Some(24.));
                }
                "\"A\"" => assert_eq!(points[0].x, 3.),
                "B" => assert_eq!(doc.ink.point_count(), 1),
                "un < deux" => {
                    assert_eq!(lang, "fr");
                    assert_eq!(points[1].t, Some(12.5));
                    assert_eq!(doc.ink.strokes[1].points[0].t, Some(50.));
                    assert_eq!(points[0].pressure, None);
                }
                "Fish & chips" => {
                    assert_eq!(source["y_axis"], "down");
                    assert_eq!(points[1].t, Some(15.625));
                    let dot = doc.ink.strokes[1].points[0];
                    assert_eq!((dot.y, dot.t, dot.pressure), (-7., Some(125.), None));
                }
                "  Dot." => assert_eq!(points[0].x, 100.),
                "A < B" => assert_eq!(points[0].pressure, Some(0.375)),
                other => panic!("unexpected label {other}"),
            }
        }
    }
    assert_eq!(m["samples"], ids.len());
    fs::remove_dir_all(out).unwrap();
    files
}

#[test]
fn unipen_writer_is_stable_across_files_and_languages() {
    let first = convert("unipen", false);
    assert_eq!(first, convert("unipen", false));
    let official = convert("unipen", true);
    let m: Value = serde_json::from_str(&official["manifest.json"]).unwrap();
    assert_eq!(
        m["counts"],
        serde_json::json!({"test/en":3,"test/fr":1,"valid/en":1})
    );
}

#[test]
fn iam_lines_use_form_writers_and_exact_ascii_or_xml_labels() {
    let first = convert("iam-ondb", false);
    assert_eq!(first, convert("iam-ondb", false));
    let official = convert("iam-ondb", true);
    let m: Value = serde_json::from_str(&official["manifest.json"]).unwrap();
    assert_eq!(m["counts"], serde_json::json!({"train/en":2,"test/en":1}));
}
