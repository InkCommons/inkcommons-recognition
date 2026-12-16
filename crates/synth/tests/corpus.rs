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
        "d062605c02c16d5541af85d1717e42b3c8cab0eb"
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
