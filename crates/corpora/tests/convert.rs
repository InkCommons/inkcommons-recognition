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

fn detexify(out: &Path) -> BTreeMap<String, String> {
    run(
        "detexify",
        "fixture-detexify",
        "tests/data/detexify",
        out,
        &["--test-fixtures"],
    )
    .unwrap();
    let mut files = BTreeMap::new();
    for entry in walk(out) {
        let name = entry
            .strip_prefix(out)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        files.insert(name, fs::read_to_string(&entry).unwrap());
    }
    files
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(walk(&path));
        } else {
            files.push(path);
        }
    }
    files
}

#[test]
fn detexify_keeps_mapped_symbols_as_one_symbol_regions() {
    let out = output("detexify");
    let files = detexify(&out);
    assert!(run(
        "detexify",
        "fixture-detexify",
        "tests/data/detexify",
        &out,
        &["--test-fixtures"]
    )
    .is_err());
    fs::remove_dir_all(&out).unwrap();
    assert_eq!(files, detexify(&out), "conversion is deterministic");
    fs::remove_dir_all(&out).unwrap();
    assert!(!files.contains_key("NOTICE"), "fixtures are not ODbL data");
    let m: Value = serde_json::from_str(&files["manifest.json"]).unwrap();
    assert_eq!(
        (m["version"].as_u64(), m["kind"].as_str()),
        (Some(1), Some("math"))
    );
    assert_eq!(m["samples"], 6);
    assert_eq!(m["skipped"]["empty"], 1);
    assert_eq!(
        m["skipped"]["unmapped"],
        serde_json::json!({"tipa-OT1-_textturnv": 1})
    );
    let expected = BTreeMap::from([
        (1, ("\\alpha", 1, 5)),
        (2, ("<", 1, 3)),
        (4, ("\\leq", 2, 5)),
        (6, ("\\epsilon", 1, 5)),
        (7, ("\\sum", 1, 5)),
        (8, ("\\infty", 1, 7)),
    ]);
    let mut seen = BTreeMap::new();
    for (split, count) in m["counts"].as_object().unwrap() {
        let index = &files[&format!("{split}/index.jsonl")];
        assert_eq!(index.lines().count() as u64, count.as_u64().unwrap());
        for line in index.lines() {
            let row: Value = serde_json::from_str(line).unwrap();
            let id = row["id"].as_u64().unwrap();
            let path = row["path"].as_str().unwrap();
            assert_eq!(path, format!("{split}/00000/{id:08}.inkml"));
            let (doc, annotation) = inkcommons_inkml::math::read(&files[path]).unwrap();
            let region = &annotation.unwrap().regions[0];
            let truth = region.truth.as_ref().unwrap();
            assert_eq!(truth.symbols.len(), 1);
            assert!(truth.relations.is_empty());
            assert_eq!(truth.symbols[0].label, row["label"]);
            assert_eq!(truth.latex, row["label"]);
            assert_eq!(region.strokes.len(), doc.ink.strokes.len());
            assert_eq!(doc.ink.strokes[0].points[0].t, Some(0.0));
            seen.insert(
                id,
                (
                    truth.symbols[0].label.clone(),
                    doc.ink.strokes.len(),
                    doc.ink.point_count(),
                ),
            );
        }
    }
    let expected: BTreeMap<u64, (String, usize, usize)> = expected
        .into_iter()
        .map(|(id, (label, strokes, points))| (id, (label.to_string(), strokes, points)))
        .collect();
    assert_eq!(seen, expected);
}

#[test]
fn detexify_rejects_text_options_and_a_symbol_list_that_disagrees() {
    let out = output("detexify-options");
    for flag in [
        &["--language", "en"][..],
        &["--y-axis", "up"],
        &["--official-splits"],
    ] {
        let mut args = vec!["--test-fixtures"];
        args.extend_from_slice(flag);
        assert!(run(
            "detexify",
            "fixture-detexify",
            "tests/data/detexify",
            &out,
            &args
        )
        .is_err());
    }
    assert!(!out.exists());
    // An approved id with a local, invented copy whose symbol list disagrees.
    let input = output("detexify-input");
    fs::create_dir_all(&input).unwrap();
    fs::copy(
        "tests/data/detexify/detexify.sql",
        input.join("detexify.sql"),
    )
    .unwrap();
    let symbols = fs::read_to_string("tests/data/detexify/symbols.json").unwrap();
    fs::write(
        input.join("symbols.json"),
        symbols.replace("\\\\sum", "\\\\Sigma"),
    )
    .unwrap();
    let err = run(
        "detexify",
        "detexify-data",
        input.to_str().unwrap(),
        &out,
        &[],
    )
    .unwrap_err();
    assert!(err.contains("does not list it"), "{err}");
    assert!(!out.exists(), "a failed conversion leaves nothing behind");
    fs::remove_dir_all(input).unwrap();
}

#[test]
fn maths_captures_keep_only_publishable_confirmed_formulas_split_by_prompt_list() {
    let out = output("math-capture");
    // Only an approved entry converts: an unregistered id is refused.
    let err = run(
        "math-capture",
        "unregistered-volunteer-math",
        "tests/data/math-capture",
        &out,
        &[],
    )
    .unwrap_err();
    assert!(err.contains("not approved"), "{err}");
    assert!(!out.exists());
    run(
        "math-capture",
        "fixture-math-capture",
        "tests/data/math-capture",
        &out,
        &["--test-fixtures"],
    )
    .unwrap();
    let read = |p: &str| fs::read_to_string(out.join(p)).unwrap();
    let manifest: Value = serde_json::from_str(&read("manifest.json")).unwrap();
    assert_eq!(manifest["formulas"], 8);
    assert_eq!(manifest["sessions"], 4);
    // The second session did not accept CC BY 4.0: excluded.
    assert_eq!(manifest["excluded"]["unpublishable_formulas"], 1);
    // The prompt list decides the split: list 1 is test, list 2 dev (valid),
    // the Evaluate page's list eval-extra, never test or valid.
    assert_eq!(manifest["split"]["rule"], "by-prompt-list-v1");
    assert_eq!(manifest["split"]["test"], 3);
    assert_eq!(manifest["split"]["valid"], 2);
    assert_eq!(manifest["split"]["eval-extra"], 3);
    let extra: Vec<Value> = read("eval-extra/index.jsonl")
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let extra_ids: Vec<(u64, &str)> = extra
        .iter()
        .map(|r| (r["id"].as_u64().unwrap(), r["prompt"].as_str().unwrap()))
        .collect();
    assert_eq!(extra_ids, [(1, "e03"), (2, "e17"), (3, "e29")]);
    assert_eq!(extra[0]["latex"][0], r"2 y + 5 \leq 1 3");
    assert_eq!(extra[0]["path"], "eval-extra/00000001.inkml");
    let lists = manifest["prompts"].as_array().unwrap();
    assert!(lists
        .iter()
        .any(|l| l["list"] == "inkcommons-math-eval-prompts"
            && l["split"] == "eval-extra"
            && l["used"] == true));
    assert_eq!(manifest["licence"], "CC-BY-4.0");
    assert!(!out.join("train").exists());
    let dev: Vec<Value> = read("valid/index.jsonl")
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let ids: Vec<(u64, &str)> = dev
        .iter()
        .map(|r| (r["id"].as_u64().unwrap(), r["prompt"].as_str().unwrap()))
        .collect();
    assert_eq!(ids, [(7, "d13"), (8, "d37")]);
    // The dev session records its input method; the older test sessions
    // have none and convert as "unknown". Both are counted.
    assert!(dev.iter().all(|r| r["input"] == "stylus-screen"));
    // The pad's guide geometry is kept when the page recorded it.
    assert!(dev.iter().all(|r| r["guides"]
        == serde_json::json!({"xHeight": 40, "lineHeight": 153.85, "baselineY": 107.7, "unit": "CSS px"})));
    assert_eq!(
        manifest["input_methods"],
        serde_json::json!({"finger": 3, "stylus-screen": 2, "unknown": 3})
    );
    // Sessions written before `lang` and `model_shown` have neither.
    assert_eq!(manifest["langs"], serde_json::json!({"absent": 8}));
    assert_eq!(manifest["model_shown"], serde_json::json!({"absent": 8}));
    assert!(dev
        .iter()
        .all(|r| r.get("lang").is_none() && r.get("model_shown").is_none()));
    // Writing times are copied unchanged (UTC) when the page recorded them.
    let times: Vec<(&str, &str)> = dev
        .iter()
        .map(|r| {
            (
                r["startedAt"].as_str().unwrap(),
                r["endedAt"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        times,
        [
            ("2026-12-19T09:00:00.000Z", "2026-12-19T09:00:02.274Z"),
            ("2026-12-19T09:01:00.000Z", "2026-12-19T09:01:03.377Z")
        ]
    );
    assert_eq!(dev[1]["path"], "valid/00000008.inkml");
    let rows: Vec<Value> = read("test/index.jsonl")
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let prompts: Vec<&str> = rows.iter().map(|r| r["prompt"].as_str().unwrap()).collect();
    assert_eq!(prompts, ["m04", "m24", "m36"]);
    assert!(rows
        .iter()
        .all(|r| r.get("startedAt").is_none() && r.get("endedAt").is_none()));
    assert!(rows.iter().all(|r| r["input"] == "unknown"));
    assert!(
        rows.iter().all(|r| r.get("guides").is_none()),
        "older sessions have none"
    );
    assert_eq!(rows[2]["latex"][0], "E = m c ^ { 2 }");
    // Strokes are kept and the maths region covers them, without truth.
    let (doc, annotation) = inkcommons_inkml::math::read(&read("test/00000006.inkml")).unwrap();
    let region = &annotation.unwrap().regions[0];
    assert!(region.truth.is_none());
    assert_eq!(region.strokes.len(), doc.ink.strokes.len());
    assert_eq!(rows[2]["strokes"], doc.ink.strokes.len());
    let reference = inkcommons_math::lg::read(&read("test/00000006.lg")).unwrap();
    assert_eq!(reference.canonical_latex().unwrap(), "E = m c ^ { 2 }");
    assert!(reference.symbols.iter().all(|s| s.strokes.is_empty()));
    // The same input gives the same bytes.
    let again = output("math-capture-again");
    run(
        "math-capture",
        "fixture-math-capture",
        "tests/data/math-capture",
        &again,
        &["--test-fixtures"],
    )
    .unwrap();
    for index in [
        "test/index.jsonl",
        "valid/index.jsonl",
        "eval-extra/index.jsonl",
    ] {
        assert_eq!(read(index), fs::read_to_string(again.join(index)).unwrap());
    }
    fs::remove_dir_all(&out).unwrap();
    fs::remove_dir_all(&again).unwrap();
}

#[test]
fn multiline_captures_go_to_valid_and_test_by_prompt_split_never_train() {
    let out = output("multiline-capture");
    // Only an approved entry converts: an unregistered id is refused.
    let err = run(
        "multiline-capture",
        "unregistered-volunteer-multiline",
        "tests/data/multiline-capture",
        &out,
        &[],
    )
    .unwrap_err();
    assert!(err.contains("not approved"), "{err}");
    assert!(!out.exists());
    run(
        "multiline-capture",
        "fixture-multiline-capture",
        "tests/data/multiline-capture",
        &out,
        &["--test-fixtures"],
    )
    .unwrap();
    let read = |p: &str| fs::read_to_string(out.join(p)).unwrap();
    let manifest: Value = serde_json::from_str(&read("manifest.json")).unwrap();
    assert_eq!(manifest["kind"], "multiline");
    assert_eq!(manifest["samples"], 5);
    assert_eq!(manifest["sessions"], 3);
    assert_eq!(manifest["excluded"]["unpublishable_samples"], 1);
    assert_eq!(manifest["split"]["rule"], "by-prompt-split-v1");
    assert_eq!(manifest["split"]["valid"], 3);
    assert_eq!(manifest["split"]["test"], 2);
    assert_eq!(manifest["split"]["train"], 0);
    assert!(!out.join("train").exists());
    assert_eq!(manifest["langs"], serde_json::json!({"en": 2, "fr": 3}));
    assert_eq!(manifest["stroke_lines"], 3);
    let rows = |split: &str| -> Vec<Value> {
        read(&format!("{split}/index.jsonl"))
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    };
    let (test, valid) = (rows("test"), rows("valid"));
    // Each row names its split, taken from the prompt list: the capture's
    // manifest has none.
    assert!(test.iter().all(|r| r["split"] == "test"));
    assert!(valid.iter().all(|r| r["split"] == "valid"));
    let prompts = |rows: &[Value]| -> Vec<String> {
        rows.iter()
            .map(|r| r["prompt"].as_str().unwrap().to_string())
            .collect()
    };
    // Test prompts p09 (fr) and p25 (en); dev prompts p01, p08 (fr), p17 (en).
    let mut t = prompts(&test);
    t.sort();
    assert_eq!(t, ["p09", "p25"]);
    let mut v = prompts(&valid);
    v.sort();
    assert_eq!(v, ["p01", "p08", "p17"]);
    let p01 = valid.iter().find(|r| r["prompt"] == "p01").unwrap();
    assert_eq!(p01["truth"], "Le jardin dort.\nLa pluie tombe.");
    assert_eq!(p01["lines"], 2);
    assert_eq!(p01["lang"], "fr");
    assert_eq!(p01["paper"], "lines");
    assert_eq!(p01["input"], "stylus-screen");
    assert_eq!(p01["strokeLines"].as_array().unwrap().len(), 2);
    let free = valid.iter().find(|r| r["prompt"] == "p08").unwrap();
    assert!(free["lines"].is_null());
    assert_eq!(free["strokeLines"].as_array().unwrap().len(), 1);
    let p17 = valid.iter().find(|r| r["prompt"] == "p17").unwrap();
    assert!(p17.get("strokeLines").is_none());
    // The InkML keeps the line break and every stroke.
    let doc = inkcommons_inkml::read(&read(p01["path"].as_str().unwrap())).unwrap();
    assert_eq!(
        doc.annotation("truth"),
        Some("Le jardin dort.\nLa pluie tombe.")
    );
    assert_eq!(
        doc.annotation("source"),
        Some("inkcommons-volunteer-multiline")
    );
    assert_eq!(doc.annotation("prompt"), Some("p01"));
    assert_eq!(doc.ink.strokes.len(), p01["strokes"]);
    // refs.tsv escapes the break, as inkrec score-lines reads it.
    let id = format!("{:08}", p01["id"].as_u64().unwrap());
    assert!(
        read("valid/refs.tsv").contains(&format!("{id}\tp01\tLe jardin dort.\\nLa pluie tombe.\n"))
    );
    // The same input gives the same bytes.
    let again = output("multiline-capture-again");
    run(
        "multiline-capture",
        "fixture-multiline-capture",
        "tests/data/multiline-capture",
        &again,
        &["--test-fixtures"],
    )
    .unwrap();
    for file in ["test/index.jsonl", "valid/index.jsonl", "valid/refs.tsv"] {
        assert_eq!(read(file), fs::read_to_string(again.join(file)).unwrap());
    }
    fs::remove_dir_all(&out).unwrap();
    fs::remove_dir_all(&again).unwrap();
}

/// A store-only ZIP of a directory's files, names relative and `/`-separated,
/// as the site writes them (no compression, no directory entries).
fn store_zip(dir: &Path) -> Vec<u8> {
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = !0u32;
        for &b in bytes {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }
    let mut names = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                names.push(p);
            }
        }
    }
    names.sort();
    let (mut body, mut central) = (Vec::new(), Vec::new());
    for path in &names {
        let name = path
            .strip_prefix(dir)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        let data = fs::read(path).unwrap();
        let (crc, size, offset) = (crc32(&data), data.len() as u32, body.len() as u32);
        let common = |v: &mut Vec<u8>| {
            v.extend([20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]);
            v.extend(crc.to_le_bytes());
            v.extend(size.to_le_bytes());
            v.extend(size.to_le_bytes());
            v.extend((name.len() as u16).to_le_bytes());
            v.extend([0, 0]);
        };
        body.extend(0x0403_4b50u32.to_le_bytes());
        common(&mut body);
        body.extend(name.as_bytes());
        body.extend(&data);
        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend([20, 0]);
        common(&mut central);
        central.extend([0; 8]);
        central.extend([0; 4]);
        central.extend(offset.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let start = body.len() as u32;
    let n = names.len() as u16;
    body.extend(&central);
    body.extend(0x0605_4b50u32.to_le_bytes());
    body.extend([0, 0, 0, 0]);
    body.extend(n.to_le_bytes());
    body.extend(n.to_le_bytes());
    body.extend((central.len() as u32).to_le_bytes());
    body.extend(start.to_le_bytes());
    body.extend([0, 0]);
    body
}

#[test]
fn maths_reexport_counts_one_run_regardless_of_the_capture_input_method() {
    let source = Path::new("tests/data/session-capture");
    let dir = output("math-reexport");
    fs::create_dir_all(&dir).unwrap();
    // The full session and a standalone export of its second run.
    let input = dir.join("uploads");
    fs::create_dir(&input).unwrap();
    fs::write(input.join("a.zip"), store_zip(source)).unwrap();
    let single = dir.join("single");
    fs::create_dir(&single).unwrap();
    for file in fs::read_dir(source.join("run-02")).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), single.join(file.file_name())).unwrap();
    }
    let read = |file: &Path| -> Value { serde_json::from_slice(&fs::read(file).unwrap()).unwrap() };
    let shared = read(&source.join("manifest.json"));
    let file = single.join("manifest.json");
    let mut m = read(&file);
    for key in ["units", "contributor", "licence", "publishable"] {
        m[key] = shared[key].clone();
    }
    m["device"] = "computer".into();
    m["input"] = serde_json::json!({"method":"mouse","guessed":"mouse"});
    let standalone = input.join("b.zip");
    let update = |m: &Value| {
        fs::write(&file, m.to_string()).unwrap();
        fs::write(&standalone, store_zip(&single)).unwrap();
    };
    update(&m);
    let out = output("math-reexport-out");
    let convert = || {
        run(
            "math-capture",
            "inkcommons-volunteer-math",
            input.to_str().unwrap(),
            &out,
            &[],
        )
    };
    let check = || {
        convert().unwrap();
        let manifest = read(&out.join("manifest.json"));
        assert_eq!(manifest["formulas"], 2);
        assert_eq!(manifest["sessions"], 1);
        assert_eq!(manifest["excluded"]["duplicate_sessions"], 1);
        assert_eq!(manifest["excluded"]["duplicate_formulas"], 2);
        assert_eq!(manifest["input_methods"]["unknown"], 2);
        let index = fs::read_to_string(out.join("valid/index.jsonl")).unwrap();
        fs::remove_dir_all(&out).unwrap();
        index
    };
    let first = check();
    fs::rename(input.join("a.zip"), input.join("z.zip")).unwrap();
    assert_eq!(first, check());

    // A conflicting grant cannot be silently merged, and malformed input
    // must still fail validation, even when all InkML files are identical.
    m["contributor"]["uses"]["training"] = true.into();
    update(&m);
    assert!(convert().unwrap_err().contains("conflicting"));
    assert!(!out.exists());
    m["contributor"] = shared["contributor"].clone();
    m["input"]["method"] = "wrong".into();
    update(&m);
    assert!(convert().unwrap_err().contains("invalid capture: input"));
    assert!(!out.exists());
    // The same prompts with different ink are independent runs.
    m["input"]["method"] = "mouse".into();
    for name in ["formula-0001.inkml", "formula-0002.inkml"] {
        let path = single.join(name);
        let mut xml = fs::read_to_string(&path).unwrap();
        let start = xml.find("<trace xml:id=").unwrap();
        let x = start + xml[start..].find('>').unwrap() + 1;
        xml.replace_range(x..x + xml[x..].find(' ').unwrap(), "42");
        fs::write(path, xml).unwrap();
    }
    update(&m);
    convert().unwrap();
    let manifest = read(&out.join("manifest.json"));
    assert_eq!(manifest["formulas"], 4);
    assert_eq!(manifest["sessions"], 2);
    fs::remove_dir_all(out).unwrap();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn session_captures_convert_run_by_run_with_the_single_run_rules() {
    // The synthetic session (docs/data/session-capture.md): a words run, a
    // maths run on list 2 (dev) and a multi-line run on p01, p08 (dev) and
    // p09 (test). Each converter takes its own runs; the words run is skipped.
    let read = |out: &Path, p: &str| fs::read_to_string(out.join(p)).unwrap();
    let rows = |out: &Path, split: &str| -> Vec<Value> {
        read(out, &format!("{split}/index.jsonl"))
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    };
    let zipped = output("session-zip-input");
    fs::create_dir_all(&zipped).unwrap();
    fs::write(
        zipped.join("session.zip"),
        store_zip(Path::new("tests/data/session-capture")),
    )
    .unwrap();
    for input in ["tests/data/session-capture", zipped.to_str().unwrap()] {
        let out = output("session-math");
        run(
            "math-capture",
            "inkcommons-volunteer-math",
            input,
            &out,
            &[],
        )
        .unwrap();
        let manifest: Value = serde_json::from_str(&read(&out, "manifest.json")).unwrap();
        assert_eq!(manifest["formulas"], 2, "{input}");
        assert_eq!(manifest["split"]["valid"], 2);
        assert!(rows(&out, "valid")
            .iter()
            .all(|r| r["split"].is_null() || r["split"] == "valid"));
        fs::remove_dir_all(&out).unwrap();

        let out = output("session-lines");
        run(
            "multiline-capture",
            "inkcommons-volunteer-multiline",
            input,
            &out,
            &[],
        )
        .unwrap();
        let manifest: Value = serde_json::from_str(&read(&out, "manifest.json")).unwrap();
        assert_eq!(manifest["samples"], 3, "{input}");
        assert_eq!(manifest["split"]["valid"], 2);
        assert_eq!(manifest["split"]["test"], 1);
        assert!(rows(&out, "test")
            .iter()
            .all(|r| r["split"] == "test" && r["prompt"] == "p09"));
        fs::remove_dir_all(&out).unwrap();
    }
    // The same session given twice, or a run that restates the licence, is refused.
    let twice = output("session-twice");
    fs::create_dir_all(&twice).unwrap();
    let bytes = store_zip(Path::new("tests/data/session-capture"));
    fs::write(twice.join("a.zip"), &bytes).unwrap();
    fs::write(twice.join("b.zip"), &bytes).unwrap();
    let out = output("session-twice-out");
    let err = run(
        "multiline-capture",
        "inkcommons-volunteer-multiline",
        twice.to_str().unwrap(),
        &out,
        &[],
    )
    .unwrap_err();
    assert!(err.contains("twice"), "{err}");
    assert!(!out.exists());
    let broken = output("session-broken");
    let copy = broken.join("session");
    for entry in ["manifest.json", "run-01", "run-02", "run-03"] {
        let from = Path::new("tests/data/session-capture").join(entry);
        if from.is_dir() {
            fs::create_dir_all(copy.join(entry)).unwrap();
            for f in fs::read_dir(&from).unwrap() {
                let f = f.unwrap().path();
                fs::copy(&f, copy.join(entry).join(f.file_name().unwrap())).unwrap();
            }
        } else {
            fs::create_dir_all(&copy).unwrap();
            fs::copy(&from, copy.join(entry)).unwrap();
        }
    }
    let run_manifest = copy.join("run-03/manifest.json");
    let mut m: Value = serde_json::from_str(&fs::read_to_string(&run_manifest).unwrap()).unwrap();
    m["licence"] = serde_json::json!({"id": "CC-BY-4.0"});
    fs::write(&run_manifest, m.to_string()).unwrap();
    let err = run(
        "multiline-capture",
        "inkcommons-volunteer-multiline",
        broken.to_str().unwrap(),
        &out,
        &[],
    )
    .unwrap_err();
    assert!(
        err.contains("licence belongs to the session manifest"),
        "{err}"
    );
    assert!(!out.exists());
    for dir in [zipped, twice, broken] {
        fs::remove_dir_all(dir).unwrap();
    }
}
