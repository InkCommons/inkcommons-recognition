use inkcommons_inkml::profile;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Command;

fn run(out: &Path, config: &Path, seed: &str) -> bool {
    Command::new(env!("CARGO_BIN_EXE_inksynth"))
        .arg("--out")
        .arg(out)
        .arg("--config")
        .arg(config)
        .args(["--tiny", "--seed", seed, "--limit", "20"])
        .output()
        .unwrap()
        .status
        .success()
}

fn files(dir: &Path) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        if path.is_dir() {
            for (file, contents) in files(&path) {
                result.insert(format!("{name}/{file}"), contents);
            }
        } else {
            result.insert(name.to_owned(), fs::read_to_string(path).unwrap());
        }
    }
    result
}

#[test]
fn seeded_shards_are_identical_and_disjoint_by_base_hand() {
    let base = Path::new("../../data/generated");
    fs::create_dir_all(base).unwrap();
    let dir = base.join(format!("test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let config = dir.join("config.toml");
    let defaults = include_str!("../../../data/synth/default.toml");
    fs::write(
        &config,
        defaults.replace("shard_size = 250", "shard_size = 3"),
    )
    .unwrap();
    let a = dir.join("a");
    let b = dir.join("b");
    let c = dir.join("c");
    assert!(run(&a, &config, "123"));
    assert!(!run(&a, &config, "124"));
    assert!(run(&b, &config, "123"));
    assert!(run(&c, &config, "124"));
    let corpus = files(&a);
    let replica = files(&b);
    assert!(corpus.keys().eq(replica.keys()));
    for (path, contents) in &corpus {
        assert!(contents == &replica[path], "different bytes in {path}");
    }
    let manifest: Value = serde_json::from_str(&corpus["manifest.json"]).unwrap();
    let changed = files(&c);
    fs::remove_dir_all(&dir).unwrap();
    let other: Value = serde_json::from_str(&changed["manifest.json"]).unwrap();
    assert_eq!(manifest["samples"], 20);
    assert_eq!(manifest["config"]["seed"], 123);
    assert_eq!(manifest["hands"], other["hands"]);
    assert_eq!(manifest["hands"].as_object().unwrap().len(), 10);
    assert_eq!(
        manifest["engine_commit"],
        "ef369fc07bb054d8f04d607023f3e6406fcda47a"
    );

    let mut ids = BTreeSet::new();
    let mut units = BTreeSet::new();
    for (split, count) in [("train", 8), ("valid", 1), ("test", 1)] {
        for language in ["fr", "en"] {
            let group = format!("{split}/{language}");
            assert_eq!(manifest["counts"][&group], count);
            let rows = &corpus[&format!("{group}/index.jsonl")];
            let mut hands = BTreeSet::new();
            for (i, row) in rows.lines().enumerate() {
                let row: Value = serde_json::from_str(row).unwrap();
                assert!(ids.insert(row["id"].as_u64().unwrap()));
                let path = row["path"].as_str().unwrap();
                assert!(path.starts_with(&format!("{group}/{:05}/", i / 3)));
                let (doc, p) = profile::read(&corpus[path]).unwrap();
                assert_eq!(p.language.as_deref(), Some(language));
                let hand = p.hand.unwrap();
                assert_eq!(row["hand"], hand);
                assert_eq!(manifest["hands"][&hand], split);
                assert!(hands.insert(hand));
                let meta: Value = serde_json::from_str(&p.source.unwrap()).unwrap();
                assert_eq!(meta["writer"], row["writer"]);
                assert_eq!(meta["unit"], row["unit"]);
                assert!(meta["augmentation"]["rate_hz"].is_number());
                assert!(meta["parameters"]["pressure"].is_number());
                units.insert(meta["unit"].as_str().unwrap().to_owned());
                assert!(p.seed.is_some() && p.recognition.is_none());
                let truth = p.truth.unwrap();
                assert_eq!(
                    p.truth_spans.len(),
                    truth.chars().filter(|c| *c != ' ').count()
                );
                let covered: usize = p
                    .truth_spans
                    .iter()
                    .flat_map(|s| &s.ink)
                    .map(|r| (r.end - r.start) as usize)
                    .sum();
                assert_eq!(covered, doc.ink.point_count());
                let mut last = -1.;
                for point in doc.ink.strokes.iter().flat_map(|s| &s.points) {
                    assert!(point.t.unwrap() >= last);
                    last = point.t.unwrap();
                    assert!((0.0..=1.0).contains(&point.pressure.unwrap()));
                }
            }
            assert_eq!(hands.len(), count);
        }
    }
    assert_eq!(ids.len(), 20);
    assert_eq!(units.len(), 2);
    assert!(changed
        .iter()
        .any(|(path, xml)| path.ends_with(".inkml") && !corpus.values().any(|v| v == xml)));
}

#[test]
fn tablet_replays_writer_settings_spans_and_ticks() {
    let dir = Path::new("../../data/generated").join(format!("tablet-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let config = dir.join("config.toml");
    // Force both languages to share one writer per hand.
    let recipe = include_str!("../../../data/synth/tablet.toml");
    fs::write(
        &config,
        recipe.replace("writers_per_hand = 32", "writers_per_hand = 1"),
    )
    .unwrap();
    for run_id in ["a", "b"] {
        assert!(run(&dir.join(run_id), &config, "42"));
    }
    let corpus = files(&dir.join("a"));
    assert!(corpus == files(&dir.join("b")));
    let manifest: Value = serde_json::from_str(&corpus["manifest.json"]).unwrap();
    assert_eq!(manifest["config"]["tablet"]["immediate_marks"], 0.6);
    let mut writers = BTreeMap::new();
    let mut lifts = 0;
    for (_, xml) in corpus.iter().filter(|(path, _)| path.ends_with(".inkml")) {
        let (doc, ann) = profile::read(xml).unwrap();
        let meta: Value = serde_json::from_str(&ann.source.unwrap()).unwrap();
        assert_eq!(meta["unit"], "word");
        let mut style = meta["tablet"].clone();
        assert!(style
            .as_object_mut()
            .unwrap()
            .remove("elastic")
            .unwrap()
            .is_number());
        let writer = meta["writer"].as_str().unwrap().to_owned();
        assert_eq!(writers.entry(writer).or_insert(style.clone()), &style);
        let covered: usize = ann
            .truth_spans
            .iter()
            .flat_map(|span| &span.ink)
            .map(|r| (r.end - r.start) as usize)
            .sum();
        assert_eq!(covered, doc.ink.point_count());
        let mut last = None;
        for stroke in &doc.ink.strokes {
            for (i, p) in stroke.points.iter().enumerate() {
                let t = p.t.unwrap();
                assert_eq!(t % 10., 0.);
                match last {
                    None => assert_eq!(t, 0.),
                    Some(prev) if i == 0 => {
                        lifts += 1;
                        assert!((90.0..=230.0).contains(&(t - prev)));
                    }
                    Some(prev) => assert_eq!(t - prev, 10.),
                }
                last = Some(t);
            }
        }
    }
    assert_eq!(writers.len(), 10);
    assert!(lifts > 0);
    for invalid in [
        recipe.replace("immediate_marks = 0.6", "immediate_marks = 1.1"),
        recipe.replace("[0.02, 0.10]", "[0.20, 0.10]"),
        recipe.replace("[0.0, 0.0]", "[0.0, 0.1]"),
    ] {
        fs::write(&config, invalid).unwrap();
        assert!(!run(&dir.join("invalid"), &config, "42"));
        assert!(!dir.join("invalid").exists());
    }
    fs::remove_dir_all(dir).unwrap();
}

/// Trace elements only: robust twins differ from their plain sample in the
/// source annotation, and in the truth when a capital is drawn.
fn traces(xml: &str) -> Vec<&str> {
    xml.split("<trace xml:id").skip(1).collect()
}

#[test]
fn robust_corpora_are_twins_with_valid_spans_and_recorded_variants() {
    let dir = Path::new("../../data/generated").join(format!("robust-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let mix = include_str!("../../../data/synth/m28/robust.toml");
    let (plain, _) = mix.split_once("[robustness]").unwrap();
    let zero = mix
        .replace("capital = 0.3", "capital = 0.0")
        .replace("print = 0.2", "print = 0.0")
        .replace("lifts = 0.5", "lifts = 0.0")
        .replace("mouse = 0.3", "mouse = 0.0");
    let all = mix
        .replace("capital = 0.3", "capital = 1.0")
        .replace("lifts = 0.5", "lifts = 1.0")
        .replace("mouse = 0.3", "mouse = 1.0");
    for (name, config) in [
        ("plain", plain),
        ("zero", &zero),
        ("mix", mix),
        ("all", &all),
    ] {
        let path = dir.join(format!("{name}.toml"));
        fs::write(&path, config).unwrap();
        assert!(run(&dir.join(name), &path, "42"), "{name}");
    }
    let plain = files(&dir.join("plain"));
    let zero = files(&dir.join("zero"));
    let mix = files(&dir.join("mix"));
    let all = files(&dir.join("all"));
    let mut variants = BTreeSet::new();
    for (path, xml) in plain.iter().filter(|(p, _)| p.ends_with(".inkml")) {
        // All-zero probabilities: the same ink, byte for byte.
        assert_eq!(traces(xml), traces(&zero[path]), "{path}");
        let (_, base) = profile::read(xml).unwrap();
        for twin in [&mix[path], &all[path]] {
            let (doc, p) = profile::read(twin).unwrap();
            let truth = p.truth.unwrap();
            // Same prompt, possibly with a capital first letter.
            assert_eq!(
                truth.to_lowercase(),
                base.truth.as_ref().unwrap().to_lowercase()
            );
            assert_eq!(p.hand, base.hand);
            assert_eq!(
                p.truth_spans.len(),
                truth.chars().filter(|c| *c != ' ').count()
            );
            let covered: usize = p
                .truth_spans
                .iter()
                .flat_map(|s| &s.ink)
                .map(|r| (r.end - r.start) as usize)
                .sum();
            assert_eq!(covered, doc.ink.point_count());
            let meta: Value = serde_json::from_str(&p.source.unwrap()).unwrap();
            let robust = &meta["robustness"];
            for v in robust["variants"].as_array().unwrap() {
                variants.insert(v.as_str().unwrap().to_owned());
            }
            if robust["mouse"].is_object() {
                for point in doc.ink.strokes.iter().flat_map(|s| &s.points) {
                    assert_eq!(point.pressure, Some(0.5));
                }
            }
            assert_eq!(
                robust["capital"].as_bool().unwrap(),
                truth.chars().next() != base.truth.as_ref().unwrap().chars().next()
            );
        }
    }
    for v in ["capital", "print", "lifts", "mouse"] {
        assert!(variants.contains(v), "{v}");
    }
    // The index records the variants of every robust sample.
    let index = &all["train/fr/index.jsonl"];
    assert!(index.lines().all(|row| row.contains("\"variants\":")));
    assert!(!plain["train/fr/index.jsonl"].contains("variants"));
    fs::remove_dir_all(dir).unwrap();
}
