use inkcommons_inkml::profile;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, io::Cursor, path::Path, process::Command};

fn decode(path: &Path, width: usize, height: usize) -> Vec<u8> {
    let mut reader = png::Decoder::new(Cursor::new(fs::read(path).unwrap()))
        .read_info()
        .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut bytes).unwrap();
    assert_eq!((info.width as usize, info.height as usize), (width, height));
    bytes.truncate(info.buffer_size());
    bytes
}

#[test]
fn seeded_pixels_and_regions_match_source_ink() {
    let root = Path::new("../../data/generated").join(format!("images-{}", std::process::id()));
    for (lines, expected) in [
        (
            "1",
            "5cd06ca6bd65ffb620389789875d1534f95ca0bb95d68d062a1923991e9964aa",
        ),
        (
            "2",
            "dbe49160a14bc464848fc5a08eb84d618e59690e846bdac35c7eae25aa8193d4",
        ),
    ] {
        let out = root.join(lines);
        let status = Command::new(env!("CARGO_BIN_EXE_inksynth"))
            .args([
                "images",
                "--tiny",
                "--seed",
                "42",
                "--limit",
                "1",
                "--lines",
                lines,
                "--capture",
                "photo",
                "--ruling",
                "seyes",
                "--out",
            ])
            .arg(&out)
            .status()
            .unwrap();
        assert!(status.success());
        let read =
            |s: &str| -> Value { serde_json::from_slice(&fs::read(out.join(s)).unwrap()).unwrap() };
        let manifest = read("manifest.json");
        assert_eq!(manifest["images"]["format"], "inksynth-regions-0");
        let row = read("train/fr/index.jsonl");
        assert_eq!(row["paper"]["capture"], "photo");
        assert_eq!(row["paper"]["ruling"], "seyes");
        let w = row["width"].as_u64().unwrap() as usize;
        let h = row["height"].as_u64().unwrap() as usize;
        let load = |field: &str| decode(&out.join(row[field].as_str().unwrap()), w, h);
        let pixels = load("path");
        assert_eq!(hex::encode(Sha256::digest(pixels)), expected);
        assert_eq!(row["rgb_sha256"], expected);

        let mut texts = Vec::new();
        for line in row["lines"].as_array().unwrap() {
            let xml = fs::read_to_string(out.join(line["inkml"].as_str().unwrap())).unwrap();
            assert_eq!(line["sha256"], hex::encode(Sha256::digest(&xml)));
            let (_, ann) = profile::read(&xml).unwrap();
            let source: Value = serde_json::from_str(&ann.source.unwrap()).unwrap();
            assert_eq!(source["writer"], row["writer"]);
            texts.push(ann.truth.unwrap());
        }
        assert_eq!(texts.len().to_string(), lines);
        let truth = texts.join("\n");
        assert_eq!(row["text"], truth);
        let mask = load("mask");
        let mut covered = vec![false; w * h];
        let boxes: Vec<Option<[usize; 4]>> = serde_json::from_value(row["boxes"].clone()).unwrap();
        assert_eq!(truth.chars().count(), boxes.len());
        for (c, bounds) in truth.chars().zip(boxes) {
            assert_eq!(c.is_whitespace(), bounds.is_none());
            if let Some([l, t, r, b]) = bounds {
                assert!(l < r && r <= w && t < b && b <= h);
                // Each edge of a tight box touches foreground.
                for x in [l, r - 1] {
                    assert!((t..b).any(|y| mask[y * w + x] > 0));
                }
                for y in [t, b - 1] {
                    assert!((l..r).any(|x| mask[y * w + x] > 0));
                }
                for y in t..b {
                    covered[y * w + l..y * w + r].fill(true);
                }
            }
        }
        assert!(mask.iter().zip(covered).all(|(&v, c)| v == 0 || c));
    }
    fs::remove_dir_all(root).unwrap();
}

/// Opt-in page layout: a hand-made synthetic population with a wide line
/// spacing lays three lines out further apart than the fixed rows.
#[test]
fn page_layout_is_opt_in_and_drawn_from_a_population_only() {
    let root =
        Path::new("../../data/generated").join(format!("images-layout-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let summary = |mean: f64| {
        serde_json::json!({ "kind": "continuous", "unit": "x_height", "n": 40, "n_of": "line_pairs",
            "status": "ok", "within": { "mean": mean, "sd": 0.0 }, "between": { "mean": mean, "sd": 0.0 } })
    };
    let mut population = serde_json::json!({
        "format": "inkcommons-style-profile", "version": 1, "scope": "population",
        "layout": { "line": { "spacing": summary(7.0), "margin_drift": summary(0.5) } },
        "privacy": { "classification": "aggregate", "publishable": true },
    });
    let path = root.join("population.json");
    fs::write(&path, population.to_string()).unwrap();
    let run = |out: &Path, layout: Option<&Path>| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_inksynth"));
        cmd.args([
            "images", "--tiny", "--seed", "42", "--limit", "1", "--lines", "3",
        ]);
        if let Some(p) = layout {
            cmd.arg("--page-layout").arg(p);
        }
        cmd.arg("--out").arg(out).status().unwrap().success()
    };
    let read = |out: &Path, s: &str| -> Value {
        serde_json::from_slice(&fs::read(out.join(s)).unwrap()).unwrap()
    };
    assert!(run(&root.join("rows"), None));
    let rows = read(&root.join("rows"), "train/fr/index.jsonl");
    assert!(rows.get("page_layout").is_none());
    assert!(
        read(&root.join("rows"), "manifest.json")["images"]["options"]
            .get("page_layout")
            .is_none()
    );

    assert!(run(&root.join("page"), Some(&path)));
    let page = read(&root.join("page"), "train/fr/index.jsonl");
    let drawn = &page["page_layout"]["drawn"];
    assert_eq!(drawn["line_spacing"], 7.0);
    assert_eq!(drawn["margin_drift"], 0.5);
    let defaults: Vec<&str> = page["page_layout"]["defaults"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(defaults.contains(&"baseline_bow") && !defaults.contains(&"line_spacing"));
    assert_eq!(page["text"], rows["text"]);
    assert!(
        page["height"].as_u64() > rows["height"].as_u64(),
        "{} vs {}",
        page["height"],
        rows["height"]
    );
    let options = &read(&root.join("page"), "manifest.json")["images"]["options"];
    assert_eq!(options["page_layout"]["sha256"].as_str().unwrap().len(), 64);
    let boxes: Vec<Option<[usize; 4]>> = serde_json::from_value(page["boxes"].clone()).unwrap();
    let (w, h) = (
        page["width"].as_u64().unwrap() as usize,
        page["height"].as_u64().unwrap() as usize,
    );
    for [l, t, r, b] in boxes.into_iter().flatten() {
        assert!(l < r && r <= w && t < b && b <= h);
    }

    // Never an individual profile, nor a population of fewer than 5 writers.
    population["scope"] = serde_json::json!("individual");
    fs::write(&path, population.to_string()).unwrap();
    assert!(!run(&root.join("individual"), Some(&path)));
    population["scope"] = serde_json::json!("population");
    population["privacy"]["publishable"] = serde_json::json!(false);
    fs::write(&path, population.to_string()).unwrap();
    assert!(!run(&root.join("small"), Some(&path)));
    fs::remove_dir_all(root).unwrap();
}
