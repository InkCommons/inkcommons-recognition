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
            "cc68cf48814401a98731b95f34bfb38697ef2ee7afa55094dc1d44dbe4394505",
        ),
        (
            "2",
            "75bf4b25a289c3b36ba5b2aaf0442edfc4aa963fcada997b64ff63835fc4fa93",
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
        assert_eq!(format!("{:x}", Sha256::digest(pixels)), expected);
        assert_eq!(row["rgb_sha256"], expected);

        let mut texts = Vec::new();
        for line in row["lines"].as_array().unwrap() {
            let xml = fs::read_to_string(out.join(line["inkml"].as_str().unwrap())).unwrap();
            assert_eq!(line["sha256"], format!("{:x}", Sha256::digest(&xml)));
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
