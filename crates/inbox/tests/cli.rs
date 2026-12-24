//! The `inkinbox registry` commands, run as a maintainer would, on
//! synthetic captures in a private root outside the checkout.
mod common;

use common::*;
use inkcommons_inbox::ingest::{ingest_bytes, Context};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn private_root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "inkinbox-cli-{name}-{}",
        inkcommons_inbox::util::random_hex(6).unwrap()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    dir
}

fn config(root: &Path) -> PathBuf {
    config_own(root, &[])
}

/// A config listing `own` in `own_captures`: the maintainer's own ink.
fn config_own(root: &Path, own: &[&str]) -> PathBuf {
    let path = root.join("ingest.toml");
    std::fs::write(
        &path,
        format!(
            "private_root = \"{}\"\nrebuild_math = false\nown_captures = {:?}\n",
            root.join("private").display(),
            own
        ),
    )
    .unwrap();
    path
}

fn inkinbox(config: &Path, args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_inkinbox"))
        .args(args)
        .arg("--config")
        .arg(config)
        .env_remove("INKCOMMONS_PRIVATE")
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn file(root: &Path, zip: &[u8]) -> String {
    let mut ctx = Context::new(root.join("private"));
    ctx.date = Some("2026-01-02".into());
    ctx.rebuild_math = false;
    let report = ingest_bytes(&ctx, zip, "capture.zip", "test");
    report["destination"]
        .as_str()
        .unwrap_or_else(|| panic!("not filed: {report}"))
        .trim_start_matches("captures/")
        .to_string()
}

#[test]
fn registry_route_records_a_decision_with_the_page_rules() {
    let root = private_root("route");
    let cfg = config(&root);
    let eval_list = file(&root, &allow_training(&math_eval_zip()));
    let dev_list = file(&root, &allow_training(&math_v2_zip()));

    // The Evaluate page's maths list, with consent: to training.
    let (ok, out, err) = inkinbox(
        &cfg,
        &[
            "registry",
            "route",
            &eval_list,
            "--route",
            "train",
            "--note",
            "fine-tune",
            "--by",
            "tester",
        ],
    );
    assert!(ok, "{err}");
    let d: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(d["route"], "train");
    assert_eq!(d["samples"], 3);
    assert_eq!(d["by"], "tester (cli)");
    let (ok, list, _) = inkinbox(&cfg, &["registry", "list", "--route", "train"]);
    assert!(ok);
    assert_eq!(list.lines().count(), 3);
    let registry = std::fs::read_to_string(root.join("private/registry.toml")).unwrap();
    assert!(registry.contains("note = \"fine-tune\""));

    // A reserved dev list: refused, even with consent; nothing recorded.
    let (ok, _, err) = inkinbox(&cfg, &["registry", "route", &dev_list, "--route", "train"]);
    assert!(!ok);
    assert!(err.contains("reserved"), "{err}");
    let (_, list, _) = inkinbox(&cfg, &["registry", "list"]);
    assert_eq!(list.lines().count(), 3);

    // Usage errors.
    assert!(!inkinbox(&cfg, &["registry", "route", &eval_list]).0);
    let (ok, _, err) = inkinbox(
        &cfg,
        &[
            "registry", "route", &eval_list, "--route", "eval", "--split", "test",
        ],
    );
    assert!(!ok && err.contains("split"), "{err}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn analyse_refuses_a_final_test_list_without_the_one_time_flag() {
    let root = private_root("analyse-test");
    let cfg = config(&root);
    let id = file(&root, &math_v1_zip());
    let (ok, _, err) = inkinbox(&cfg, &["analyse", &id]);
    assert!(!ok);
    assert!(err.contains("--read-test-once"), "{err}");
    assert!(!root
        .join("private/captures")
        .join(&id)
        .join("analysis")
        .exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn multiline_captures_go_to_the_split_of_each_prompt_never_to_training() {
    let root = private_root("multiline");
    let cfg = config(&root);
    let mixed = file(&root, &multiline_fr_zip());
    let dev = file(&root, &multiline_dev_only_zip());
    let route = |id: &str, extra: &[&str]| {
        let mut args = vec!["registry", "route", id];
        args.extend_from_slice(extra);
        inkinbox(&cfg, &args)
    };
    // Never training, even with the contributor's tick.
    let (ok, _, err) = route(&dev, &["--route", "train"]);
    assert!(!ok && err.contains("reserved"), "{err}");
    // A dev-only capture: dev, never test or eval-private.
    let (ok, _, err) = route(&dev, &["--route", "eval", "--split", "eval-private"]);
    assert!(!ok && err.contains("fixes its split"), "{err}");
    let (ok, out, err) = route(&dev, &["--route", "eval", "--split", "dev"]);
    assert!(ok, "{err}");
    let d: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(d["split"], "dev");
    // A mixed capture: every sample to the split of its prompt.
    let (ok, _, err) = route(&mixed, &["--route", "eval", "--split", "dev"]);
    assert!(!ok && err.contains("split of its prompt"), "{err}");
    let (ok, _, err) = route(
        &mixed,
        &[
            "--route",
            "eval",
            "--split",
            "dev",
            "--samples",
            "lines-0001,lines-0003",
        ],
    );
    assert!(ok, "{err}");
    let (ok, _, err) = route(
        &mixed,
        &[
            "--route",
            "eval",
            "--split",
            "test",
            "--samples",
            "lines-0002",
        ],
    );
    assert!(!ok && err.contains("confirm"), "{err}");
    let (ok, _, err) = route(
        &mixed,
        &[
            "--route",
            "eval",
            "--split",
            "test",
            "--samples",
            "lines-0002",
            "--confirm-test",
        ],
    );
    assert!(ok, "{err}");
    let (_, list, _) = inkinbox(&cfg, &["registry", "list", "--route", "eval"]);
    assert_eq!(list.lines().count(), 4, "{list}");
    // Test prompts are never analysed from the page without the flag.
    let (ok, _, err) = inkinbox(&cfg, &["analyse", &mixed]);
    assert!(!ok && err.contains("--read-test-once"), "{err}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn held_out_line_captures_never_go_to_training() {
    let root = private_root("line");
    let cfg = config(&root);
    let dev = file(&root, &line_zip("dev", &["h01", "h49"], true));
    let test = file(&root, &line_zip("test", &["h09"], true));
    let route = |id: &str, extra: &[&str]| {
        let mut args = vec!["registry", "route", id];
        args.extend_from_slice(extra);
        inkinbox(&cfg, &args)
    };
    // Never training, even with the contributor's tick.
    for id in [&dev, &test] {
        let (ok, _, err) = route(id, &["--route", "train"]);
        assert!(!ok && err.contains("reserved"), "{err}");
    }
    // The capture's split fixes the evaluation split.
    let (ok, _, err) = route(
        &dev,
        &["--route", "eval", "--split", "test", "--confirm-test"],
    );
    assert!(!ok && err.contains("fixes its split"), "{err}");
    let (ok, _, err) = route(&dev, &["--route", "eval", "--split", "dev"]);
    assert!(ok, "{err}");
    let (ok, _, err) = route(
        &test,
        &["--route", "eval", "--split", "test", "--confirm-test"],
    );
    assert!(ok, "{err}");
    // Test prompts are never analysed from the page without the flag.
    let (ok, _, err) = inkinbox(&cfg, &["analyse", &test]);
    assert!(!ok && err.contains("--read-test-once"), "{err}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn list_four_maths_samples_go_to_the_split_of_their_prompt_never_to_training() {
    let root = private_root("math-v4");
    let cfg = config(&root);
    // formula-0001 is on a dev prompt, formula-0002 and formula-0003 on test prompts.
    let mixed = file(&root, &allow_training(&math_v4_zip(["u20", "u58", "u60"])));
    let dev = file(&root, &math_v4_zip(["u01", "u02", "u03"]));
    let route = |id: &str, extra: &[&str]| {
        let mut args = vec!["registry", "route", id];
        args.extend_from_slice(extra);
        inkinbox(&cfg, &args)
    };
    // Never training, even with the contributor's tick.
    let (ok, _, err) = route(&mixed, &["--route", "train"]);
    assert!(!ok && err.contains("reserved"), "{err}");
    // A dev-only capture: dev, never test or eval-private.
    let (ok, _, err) = route(&dev, &["--route", "eval", "--split", "eval-private"]);
    assert!(!ok && err.contains("fixes its split"), "{err}");
    let (ok, _, err) = route(&dev, &["--route", "eval", "--split", "dev"]);
    assert!(ok, "{err}");
    // A mixed capture: every sample to the split of its prompt.
    let (ok, _, err) = route(&mixed, &["--route", "eval", "--split", "dev"]);
    assert!(!ok && err.contains("split of its prompt"), "{err}");
    let (ok, _, err) = route(
        &mixed,
        &[
            "--route",
            "eval",
            "--split",
            "dev",
            "--samples",
            "formula-0001",
        ],
    );
    assert!(ok, "{err}");
    let test = [
        "--route",
        "eval",
        "--split",
        "test",
        "--samples",
        "formula-0002,formula-0003",
    ];
    let (ok, _, err) = route(&mixed, &test);
    assert!(!ok && err.contains("confirm"), "{err}");
    let (ok, _, err) = route(&mixed, &[&test[..], &["--confirm-test"]].concat());
    assert!(ok, "{err}");
    // Test prompts are never analysed from the page without the flag; a
    // dev-only capture is.
    let (ok, _, err) = inkinbox(&cfg, &["analyse", &mixed]);
    assert!(!ok && err.contains("--read-test-once"), "{err}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn read_lines_refuses_test_prompts_without_the_flag() {
    let root = private_root("read-lines");
    let cfg = config(&root);
    let test = file(&root, &line_zip("test", &["h09"], false));
    let out = root.join("readings.jsonl");
    let out = out.to_str().unwrap();
    let (ok, _, err) = inkinbox(&cfg, &["read-lines", &test, out, "base=/nonexistent"]);
    assert!(!ok && err.contains("--read-test-once"), "{err}");
    assert!(!std::path::Path::new(out).exists());
    let (ok, _, err) = inkinbox(&cfg, &["read-lines", &test, out, "nodir"]);
    assert!(!ok && err.contains("NAME=DIR"), "{err}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn held_out_texts_in_any_capture_never_go_to_training() {
    let root = private_root("sealed");
    // A words capture (custom list, Evaluate or path page alike) whose first
    // sample is the text of a held-out line test prompt (h09), the second an
    // ordinary word; and one with a dev prompt's text (h01).
    let test_text = file(&root, &words_zip_texts(["a d g", "chat"]));
    let dev_text = file(&root, &words_zip_texts(["chat", "b d"]));
    // The maintainer's own ink: volunteer words never train (dataset register).
    let cfg = config_own(&root, &[&test_text, &dev_text]);
    let route = |id: &str, extra: &[&str]| {
        let mut args = vec!["registry", "route", id];
        args.extend_from_slice(extra);
        inkinbox(&cfg, &args)
    };
    let (ok, _, err) = route(&test_text, &["--route", "train"]);
    assert!(!ok, "{err}");
    assert!(
        err.contains("word-0001") && err.contains("held-out line list, test prompt h09"),
        "{err}"
    );
    assert!(err.contains("never to training"), "{err}");
    let (ok, _, err) = route(&dev_text, &["--route", "train", "--samples", "word-0002"]);
    assert!(!ok && err.contains("dev prompt h01"), "{err}");
    // The other samples may train.
    let (ok, _, err) = route(&test_text, &["--route", "train", "--samples", "word-0002"]);
    assert!(ok, "{err}");
    let (_, out, _) = inkinbox(&cfg, &["registry", "list", "--route", "train"]);
    assert_eq!(out.lines().count(), 1, "{out}");
    assert!(out.contains("word-0002"));

    // A train route recorded before this guard (or edited by hand) is never
    // listed.
    let registry = root.join("private/registry.toml");
    let text = std::fs::read_to_string(&registry).unwrap();
    let tampered = text.replacen("\"word-0002\"", "\"word-0001\", \"word-0002\"", 1);
    assert_ne!(text, tampered);
    std::fs::write(&registry, tampered).unwrap();
    let (ok, out, err) = inkinbox(&cfg, &["registry", "list", "--route", "train"]);
    assert!(ok, "{err}");
    assert_eq!(out.lines().count(), 1, "{out}");
    assert!(!out.contains("word-0001"), "{out}");
    assert!(err.contains("1 training route(s) left out"), "{err}");

    // The sealed sample may be evaluated.
    let (ok, _, err) = route(
        &test_text,
        &[
            "--route",
            "eval",
            "--split",
            "eval-private",
            "--samples",
            "word-0001",
        ],
    );
    assert!(ok, "{err}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn volunteer_words_never_go_to_training() {
    let root = private_root("words-v1");
    let cfg = config(&root);
    // Training ticked by the contributor: the dataset register still bars
    // inkcommons-volunteer-words-v1 from training (maintainer decision).
    let words = file(&root, &words_zip_texts(["chat", "lune"]));
    let (ok, _, err) = inkinbox(&cfg, &["registry", "route", &words, "--route", "train"]);
    assert!(!ok, "{err}");
    assert!(
        err.contains("inkcommons-volunteer-words-v1") && err.contains("prohibited"),
        "{err}"
    );
    assert!(
        !root.join("private/registry.toml").exists() || {
            let r = std::fs::read_to_string(root.join("private/registry.toml")).unwrap();
            !r.contains("train")
        }
    );
    // Evaluation stays possible.
    let (ok, _, err) = inkinbox(
        &cfg,
        &[
            "registry",
            "route",
            &words,
            "--route",
            "eval",
            "--split",
            "eval-private",
        ],
    );
    assert!(ok, "{err}");

    // A train route recorded before this guard (or edited by hand) is never
    // listed.
    let registry = root.join("private/registry.toml");
    let text = std::fs::read_to_string(&registry).unwrap();
    let tampered = text
        .replace("route = \"eval\"", "route = \"train\"")
        .replace("split = \"eval-private\"\n", "");
    assert_ne!(text, tampered);
    std::fs::write(&registry, tampered).unwrap();
    let (ok, out, err) = inkinbox(&cfg, &["registry", "list", "--route", "train"]);
    assert!(ok, "{err}");
    assert_eq!(out.lines().count(), 0, "{out}");
    assert!(err.contains("2 training route(s) left out"), "{err}");
    assert!(err.contains("inkcommons-volunteer-words-v1"), "{err}");

    // Listed in own_captures, the same capture is the maintainer's own ink.
    let cfg = config_own(&root, &[&words]);
    let (ok, out, err) = inkinbox(&cfg, &["registry", "list", "--route", "train"]);
    assert!(ok, "{err}");
    assert_eq!(out.lines().count(), 2, "{out}");
    let _ = std::fs::remove_dir_all(&root);
}
