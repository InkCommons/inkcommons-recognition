//! `inkrec multiline-recognize` on a tiny multi-line corpus of synthetic
//! zigzag "words", laid out as `inkcorpus convert --format multiline-capture`
//! writes it. No model: segmentation, line counts and assignment only.
use inkcommons_recognizer::{Ink, Point, Stroke};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A word-like zigzag stroke of `width` at baseline `y`, x-height 10.
fn word(x: f32, y: f32, width: f32) -> Stroke {
    let points = (0..=20)
        .map(|k| {
            let t = k as f32 / 20.;
            Point::new(x + t * width, y - if k % 2 == 0 { 0. } else { 10. })
        })
        .collect();
    Stroke { points }
}

fn corpus(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("multiline-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("valid")).unwrap();
    fs::create_dir_all(dir.join("test")).unwrap();
    // Prompt p01, two lines: three words on each, 40 apart.
    let ink = Ink {
        strokes: vec![
            word(0., 30., 50.),
            word(60., 30., 40.),
            word(110., 30., 60.),
            word(0., 70., 45.),
            word(55., 70., 50.),
            word(115., 70., 40.),
        ],
    };
    let truth = "Le jardin dort.\nLa pluie tombe.";
    let doc = inkcommons_inkml::write(
        &ink,
        &[
            ("truth", truth),
            ("source", "inkcommons-volunteer-multiline"),
            ("language", "fr"),
            ("prompt", "p01"),
        ],
    );
    fs::write(dir.join("valid/00000001.inkml"), doc).unwrap();
    let row = json!({"id": 1, "path": "valid/00000001.inkml", "prompt": "p01", "truth": truth,
                     "lines": 2, "lang": "fr", "strokes": 6,
                     "strokeLines": [[0, 1, 2], [3, 4, 5]]});
    let index = format!("{row}\n");
    fs::write(dir.join("valid/index.jsonl"), &index).unwrap();
    fs::write(dir.join("test/index.jsonl"), "").unwrap();
    let sha = |s: &str| format!("{:x}", Sha256::digest(s.as_bytes()));
    let manifest = json!({"version": 1, "kind": "multiline",
                          "index_sha256": {"valid": sha(&index), "test": sha("")}});
    fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    dir
}

fn inkrec(corpus: &Path, out: &Path, flags: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_inkrec"))
        .arg("multiline-recognize")
        .arg(corpus)
        .arg(out)
        .args(flags)
        .output()
        .unwrap();
    (
        output.status.success(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn lines_are_counted_and_strokes_assigned_without_a_model() {
    let dir = corpus("segment");
    let out = dir.join("out");
    let (ok, stdout, stderr) = inkrec(&dir, &out, &["--score"]);
    assert!(ok, "{stderr}");
    assert!(
        stdout.contains("line_count_exact\t1\t1\t1.0000"),
        "{stdout}"
    );
    assert!(stdout.contains("lines_found\t2\t2"), "{stdout}");
    assert!(stdout.contains("line_assignment\t6\t6\t1.0000"), "{stdout}");
    let lines = fs::read_to_string(out.join("lines.tsv")).unwrap();
    assert!(lines.contains("00000001\tp01\t2\t2\t6\t6"), "{lines}");
    let refs = fs::read_to_string(out.join("refs.tsv")).unwrap();
    assert_eq!(refs, "00000001\tp01\tLe jardin dort.\\nLa pluie tombe.\n");
    assert!(!out.join("hyps.tsv").exists(), "no model, no readings");
    let segmentation = fs::read_to_string(out.join("segmentation.jsonl")).unwrap();
    let row: serde_json::Value = serde_json::from_str(segmentation.trim()).unwrap();
    assert_eq!(row["lines"][0]["strokes"], json!([0, 1, 2]));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_test_split_needs_an_explicit_flag() {
    let dir = corpus("test-split");
    let (ok, _, stderr) = inkrec(&dir, &dir.join("out"), &["--split", "test"]);
    assert!(!ok && stderr.contains("--allow-test"), "{stderr}");
    assert!(!dir.join("out").exists());
    let (ok, _, stderr) = inkrec(&dir, &dir.join("out"), &["--split", "train"]);
    assert!(!ok && stderr.contains("valid or test"), "{stderr}");
    let (ok, _, stderr) = inkrec(&dir, &dir.join("out"), &["--split", "test", "--allow-test"]);
    assert!(ok, "{stderr}");
    // A model option without a model is refused.
    let (ok, _, stderr) = inkrec(&dir, &dir.join("out2"), &["--beam", "4"]);
    assert!(!ok && stderr.contains("--model"), "{stderr}");
    let (ok, _, stderr) = inkrec(&dir, &dir.join("out2"), &["--tta", "default"]);
    assert!(!ok && stderr.contains("--model"), "{stderr}");
    let (ok, _, stderr) = inkrec(&dir, &dir.join("out2"), &["--tta", "skew:1"]);
    assert!(!ok && stderr.contains("stretch"), "{stderr}");
    let (ok, _, stderr) = inkrec(&dir, &dir.join("out2"), &["--tta-pool", "0"]);
    assert!(!ok && stderr.contains("--tta-pool"), "{stderr}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_edited_index_is_refused() {
    let dir = corpus("edited");
    fs::write(dir.join("valid/index.jsonl"), "{}\n").unwrap();
    let (ok, _, stderr) = inkrec(&dir, &dir.join("out"), &[]);
    assert!(
        !ok && stderr.contains("differs from the corpus manifest"),
        "{stderr}"
    );
    fs::remove_dir_all(&dir).unwrap();
}
