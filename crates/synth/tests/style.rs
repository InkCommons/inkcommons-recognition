//! Styled corpora (M2.12): same prompts as the control pool, a fresh writer
//! per sample, reproducible, and the held-out texts kept out of training.
use inkcommons_inkml::profile;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Command;

fn run(out: &Path, config: &str, extra: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_inksynth"))
        .arg("--out")
        .arg(out)
        .args(["--config", config, "--seed", "5", "--limit", "40"])
        .args(extra)
        .output()
        .unwrap()
}

/// Every sample of a corpus: id, truth, unit and writer record.
fn rows(dir: &Path) -> BTreeMap<u64, (String, String, Value)> {
    let mut out = BTreeMap::new();
    for split in ["train", "valid", "test"] {
        for lang in ["fr", "en"] {
            let index = dir.join(split).join(lang).join("index.jsonl");
            let Ok(text) = fs::read_to_string(index) else {
                continue;
            };
            for line in text.lines() {
                let row: Value = serde_json::from_str(line).unwrap();
                let xml = fs::read_to_string(dir.join(row["path"].as_str().unwrap())).unwrap();
                let (_, p) = profile::read(&xml).unwrap();
                let meta: Value = serde_json::from_str(&p.source.unwrap()).unwrap();
                out.insert(
                    row["id"].as_u64().unwrap(),
                    (
                        p.truth.unwrap(),
                        meta["unit"].as_str().unwrap().to_owned(),
                        meta,
                    ),
                );
            }
        }
    }
    out
}

/// A copy of an M2.12 configuration without its `[coherence]` section (the
/// read-back model is not in the repository), written under `base`.
fn unchecked(base: &Path, name: &str) -> String {
    let text = fs::read_to_string(format!("../../data/synth/m212/{name}.toml")).unwrap();
    let (head, _) = text
        .split_once("\n[coherence]")
        .expect("a [coherence] section");
    let path = base.join(format!("{name}.toml"));
    fs::write(&path, head).unwrap();
    path.to_str().unwrap().to_owned()
}

#[test]
fn a_random_styled_pool_pairs_with_the_control_and_is_reproducible() {
    let base = Path::new("../../data/generated").join(format!("style-{}", std::process::id()));
    fs::create_dir_all(&base).unwrap();
    // Coherence checks need the read-back model.
    let checked = run(&base.join("x"), "../../data/synth/m212/random.toml", &[]);
    assert!(!checked.status.success());
    assert!(String::from_utf8_lossy(&checked.stderr).contains("--read-model"));
    let control = &unchecked(&base, "control");
    let random = &unchecked(&base, "random");
    let (c, r, r2) = (base.join("c"), base.join("r"), base.join("r2"));
    for (out, config) in [(&c, control), (&r, random), (&r2, random)] {
        let o = run(out, config, &[]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }
    // A population source needs a population file.
    let population = &unchecked(&base, "population");
    assert!(!run(&base.join("p"), population, &[]).status.success());
    let (rc, rr) = (rows(&c), rows(&r));
    let manifest = |d: &Path| -> Value {
        serde_json::from_str(&fs::read_to_string(d.join("manifest.json")).unwrap()).unwrap()
    };
    let (mc, mr) = (manifest(&c), manifest(&r));
    let identical = fs::read(r.join("train/fr/index.jsonl")).unwrap()
        == fs::read(r2.join("train/fr/index.jsonl")).unwrap()
        && rows(&r2)
            .iter()
            .map(|(k, v)| (k, &v.0, &v.2))
            .eq(rr.iter().map(|(k, v)| (k, &v.0, &v.2)));
    fs::remove_dir_all(&base).unwrap();
    assert!(identical, "same seed, same styled corpus");
    assert_eq!(rc.len(), 40);
    assert_eq!(rc.keys().collect::<Vec<_>>(), rr.keys().collect::<Vec<_>>());
    let mut writers = BTreeSet::new();
    for (id, (text, unit, meta)) in &rr {
        // Same prompt and unit as the control sample of the same id.
        assert_eq!((text, unit), (&rc[id].0, &rc[id].1), "sample {id}");
        assert_eq!(meta["style"]["sampler"], "random");
        assert!(rc[id].2.get("style").is_none());
        writers.insert(meta["writer"].as_str().unwrap().to_owned());
    }
    assert_eq!(writers.len(), 40, "a fresh writer per sample");
    assert_eq!(mr["style"]["source"], "random");
    assert!(mr["style"]["population_sha256"].is_null());
    // The held-out filter runs for styled pools as for the control.
    assert_eq!(mr["held_out_removed"], mc["held_out_removed"]);
    assert!(mr["held_out_removed"].as_u64().unwrap() >= 5);
}
