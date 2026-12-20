//! `inkrec batch` decoding options checked before any file is read.
use std::process::Command;

fn batch(flags: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_inkrec"))
        .args([
            "batch",
            "missing.safetensors",
            "missing-corpus",
            "valid",
            "missing-out",
        ])
        .args(flags)
        .output()
        .unwrap();
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn open_lexicon_needs_the_text_output_type() {
    for t in ["auto", "number", "alphanumeric", "inline-math"] {
        let (ok, err) = batch(&["--output-type", t, "--open-lexicon", "lm", "5"]);
        assert!(!ok && err.contains("--output-type text only"), "{t}: {err}");
    }
    let (ok, err) = batch(&["--open-lexicon", "lm", "5"]);
    assert!(!ok && err.contains("--output-type text only"), "{err}");
    let (ok, err) = batch(&["--output-type", "text", "--open-lexicon", "lm", "-1"]);
    assert!(!ok && err.contains("PENALTY >= 0"), "{err}");
    // A valid request gets past the checks and fails on the missing model.
    let (ok, err) = batch(&["--output-type", "text", "--open-lexicon", "lm", "5"]);
    assert!(!ok && !err.contains("--open-lexicon"), "{err}");
}

#[test]
fn tta_lists_are_checked() {
    for bad in ["", "stretch:0", "skew:1", "shear"] {
        let (ok, err) = batch(&["--tta", bad]);
        assert!(
            !ok && (err.contains("expected") || err.contains("invalid augmentation")),
            "{bad}: {err}"
        );
    }
    let (ok, err) = batch(&["--tta", "default", "--tta-pool", "0"]);
    assert!(!ok && err.contains("--tta-pool"), "{err}");
    let (ok, err) = batch(&["--tta", "stretch:1.3,shear:-0.1", "--tta-pool", "8"]);
    assert!(
        !ok && !err.contains("tta") && !err.contains("augmentation"),
        "{err}"
    );
}

#[test]
fn paired_bowl_comparison_requires_compatible_beam_options() {
    for flags in [
        &["--compare-bowls"][..],
        &["--compare-bowls", "--output-type", "number", "--beam", "4"],
        &["--tta", "default", "--compare-bowls", "--beam", "4"],
        &["--compare-bowls", "--beam", "1"],
    ] {
        let (ok, err) = batch(flags);
        assert!(!ok && err.contains("--compare-bowls"), "{err}");
    }
    let (ok, err) = batch(&["--compare-bowls", "--output-type", "text", "--beam", "4"]);
    assert!(!ok && !err.contains("--compare-bowls"), "{err}");
}
