//! `inkinbox graphometry profile` on synthetic captures in a private root
//! outside the checkout. No real handwriting.
mod common;

use common::*;
use inkcommons_inbox::ingest::{ingest_bytes, Context};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn private_root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "inkinbox-graphometry-{name}-{}",
        inkcommons_inbox::util::random_hex(6).unwrap()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    dir
}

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

fn file(root: &Path, zip: &[u8], date: &str) -> String {
    let mut ctx = Context::new(root.join("private"));
    ctx.date = Some(date.into());
    ctx.rebuild_math = false;
    let report = ingest_bytes(&ctx, zip, "capture.zip", "test");
    report["destination"]
        .as_str()
        .unwrap_or_else(|| panic!("not filed: {report}"))
        .trim_start_matches("captures/")
        .to_string()
}

/// A one-unit CTC model that reads `é` everywhere, written as a model folder.
fn tiny_model(root: &Path) -> PathBuf {
    use serde_json::json;
    use sha2::{Digest, Sha256};
    let alphabet = "é\n<blank>\na\n".as_bytes();
    let mut header = json!({"__metadata__": {
        "architecture":"bilstm-ctc-v1", "layers":"1", "hidden":"1", "classes":"3", "inputs":"3",
        "features_version":"1", "step":"0.5", "baseline":"0", "slant":"0",
        "alphabet_sha256":hex::encode(Sha256::digest(alphabet)),
        "id":"unit", "version":"2", "languages":"fr,en", "training_commit":"untrained"
    }});
    let mut data = Vec::new();
    let mut tensor = |name: &str, shape: &[usize], values: &[f32]| {
        let start = data.len();
        data.extend(values.iter().flat_map(|x| x.to_le_bytes()));
        header[name] = json!({"dtype":"F32","shape":shape,"data_offsets":[start, data.len()]});
    };
    for dir in ["forward", "backward"] {
        tensor(&format!("0.{dir}.Wi"), &[4, 3], &[0.2; 12]);
        tensor(&format!("0.{dir}.Wh"), &[4, 1], &[0.1; 4]);
        tensor(&format!("0.{dir}.bias"), &[4], &[0.; 4]);
    }
    tensor("head.weight", &[3, 2], &[1., 0., 0., 0., 0., 1.]);
    tensor("head.bias", &[3], &[1000., 0., 0.]);
    let mut bytes = serde_json::to_vec(&header).unwrap();
    bytes.resize(bytes.len().next_multiple_of(8), b' ');
    let dir = root.join("model");
    std::fs::create_dir_all(&dir).unwrap();
    let weights = [(bytes.len() as u64).to_le_bytes().to_vec(), bytes, data].concat();
    std::fs::write(dir.join("model.safetensors"), weights).unwrap();
    std::fs::write(dir.join("model.alphabet.txt"), alphabet).unwrap();
    dir
}

fn mode(p: &Path) -> u32 {
    std::fs::metadata(p).unwrap().permissions().mode() & 0o777
}

#[test]
fn profile_reads_training_routes_only_and_writes_private_files() {
    let root = private_root("own");
    let train = file(&root, &words_zip_texts(["é", "a"]), "2026-01-02");
    let dev = file(&root, &words_zip_texts(["soleil", "nuage"]), "2026-01-03");
    let cfg = config_own(&root, &[&train, &dev]);
    let route = |id: &str, args: &[&str]| {
        let mut all = vec!["registry", "route", id];
        all.extend_from_slice(args);
        let (ok, _, err) = inkinbox(&cfg, &all);
        assert!(ok, "{err}");
    };
    route(&train, &["--route", "train"]);
    route(&dev, &["--route", "eval", "--split", "dev"]);

    let out = root.join("graphometry/profile.json");
    let html = root.join("graphometry/profile.html");
    let model = tiny_model(&root);
    let (ok, stdout, err) = inkinbox(
        &cfg,
        &[
            "graphometry",
            "profile",
            "--own",
            "--out",
            out.to_str().unwrap(),
            "--report",
            html.to_str().unwrap(),
            "--lang",
            "fr",
            "--model",
            model.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
    assert!(err.contains("personal data"), "{err}");
    // The model reads é: the first word by CTC, the second (one stroke, one
    // letter) by stroke gaps. Dev samples are never aligned.
    assert!(err.contains("\"ctc\": 1, \"stroke-gaps\": 1"), "{err}");
    assert!(stdout.contains("profile.json"));
    assert_eq!(mode(&out), 0o600);
    assert_eq!(mode(&html), 0o600);
    assert_eq!(mode(&root.join("graphometry")), 0o700);
    let text = std::fs::read_to_string(&out).unwrap();
    for word in [
        "chaton",
        "lune",
        "soleil",
        "nuage",
        "word-0001",
        "2026-01-02",
    ] {
        assert!(!text.contains(word), "{word} in the profile");
    }
    let p: serde_json::Value = serde_json::from_str(&text).unwrap();
    // Set STYLE_PROFILE_DUMP=DIR to validate this synthetic profile against the schema.
    if let Ok(dir) = std::env::var("STYLE_PROFILE_DUMP") {
        std::fs::write(format!("{dir}/inbox.json"), &text).unwrap();
    }
    assert_eq!(p["format"], "inkcommons-style-profile");
    assert_eq!(p["input"]["samples"], 2);
    assert_eq!(p["input"]["files"], 2);
    assert_eq!(p["input"]["roles"]["training"], 2);
    assert_eq!(p["input"]["excluded"]["dev"], 2);
    assert_eq!(p["input"]["text_aligned"], true);
    assert_eq!(p["input"]["alignment"], "forced");
    assert_eq!(p["privacy"]["publishable"], false);
    assert_eq!(
        p["measures"]["letter.ascender_ratio"]["status"],
        "unavailable"
    );
    let page = std::fs::read_to_string(&html).unwrap();
    assert!(page.contains("Profil de style") && !page.contains("soleil"));

    // A second run replaces the files, still private.
    let (ok, _, err) = inkinbox(
        &cfg,
        &[
            "graphometry",
            "profile",
            "--own",
            "--out",
            out.to_str().unwrap(),
            "--no-align",
        ],
    );
    assert!(ok, "{err}");
    assert_eq!(mode(&out), 0o600);
    let p: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(p["input"]["alignment"], "none");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn profile_refuses_git_trees_and_captures_without_training_routes() {
    let root = private_root("refuse");
    let words = file(&root, &words_zip_texts(["chat", "lune"]), "2026-01-02");
    let cfg = config_own(&root, &[]);
    // Inside this checkout: refused before anything is read.
    let inside = Path::new(env!("CARGO_MANIFEST_DIR")).join("profile-test.json");
    let (ok, _, err) = inkinbox(
        &cfg,
        &[
            "graphometry",
            "profile",
            &words,
            "--out",
            inside.to_str().unwrap(),
        ],
    );
    assert!(!ok && err.contains("Git working tree"), "{err}");
    assert!(!inside.exists());
    // A volunteer capture without a training route: nothing to profile.
    let out = root.join("p.json");
    let (ok, _, err) = inkinbox(
        &cfg,
        &[
            "graphometry",
            "profile",
            &words,
            "--out",
            out.to_str().unwrap(),
        ],
    );
    assert!(!ok && err.contains("no training-routed sample"), "{err}");
    assert!(!out.exists());
    // --own and capture ids together: usage error.
    let (ok, _, _) = inkinbox(
        &cfg,
        &[
            "graphometry",
            "profile",
            "--own",
            &words,
            "--out",
            out.to_str().unwrap(),
        ],
    );
    assert!(!ok);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn notice_versions_before_1_2_never_cover_style_measurement() {
    use inkcommons_inbox::graphometry::notice_covers;
    for v in ["1.2", "1.10", "2", "2.0", "1.2.1", " 1.3 "] {
        assert!(notice_covers(v), "{v}");
    }
    for v in ["1.0", "1.1", "1", "0.9", "", "draft", "1.x"] {
        assert!(!notice_covers(v), "{v}");
    }
}

#[test]
fn only_notice_1_2_itself_promised_that_names_are_never_generated() {
    use inkcommons_inbox::graphometry::notice_promises_names;
    for v in ["1.2", " 1.2 ", "1.2.0"] {
        assert!(notice_promises_names(v), "{v}");
    }
    for v in ["1.1", "1.3", "1.20", "2", "1", "", "x", "1.2.1"] {
        assert!(!notice_promises_names(v), "{v}");
    }
}

/// A contributor's capture, routed to training, recorded under `notice`.
fn contributor_capture(root: &Path, cfg: &Path, date: &str, notice: &str, variant: bool) -> String {
    let mut zip = allow_training(&math_eval_zip());
    if variant {
        // The same capture with its entries in another order: other ZIP bytes.
        let files = inkcommons_inbox::zip::read(&zip, &Default::default()).unwrap();
        let mut entries: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_slice()))
            .collect();
        entries.reverse();
        zip = inkcommons_inbox::zip::write(&entries);
    }
    let id = file(root, &zip, date);
    let mut ctx = Context::new(root.join("private"));
    ctx.rebuild_math = false;
    let l = inkcommons_inbox::store::open(&ctx, &id).unwrap();
    let sender = inkcommons_inbox::consent::Sender::new(
        Some("writer@example.org"),
        Some(date),
        None,
        Some(notice),
    )
    .unwrap();
    inkcommons_inbox::consent::record(&ctx, &l.sha256, &sender, "test").unwrap();
    let (ok, _, err) = inkinbox(cfg, &["registry", "route", &id, "--route", "train"]);
    assert!(ok, "{err}");
    id
}

#[test]
fn the_profile_command_refuses_captures_recorded_before_notice_1_2() {
    let root = private_root("notice");
    let cfg = config_own(&root, &[]);
    let old = contributor_capture(&root, &cfg, "2026-01-02", "1.1", false);
    let new = contributor_capture(&root, &cfg, "2026-01-03", "1.2", true);
    let out = root.join("p.json");
    let run = |ids: &[&str]| {
        let mut args = vec!["graphometry", "profile"];
        args.extend_from_slice(ids);
        args.extend(["--no-align", "--out", out.to_str().unwrap()]);
        inkinbox(&cfg, &args)
    };
    // Both given: only the 1.2 capture is read; the other is refused, by reason.
    let (ok, _, err) = run(&[&old, &new]);
    assert!(ok, "{err}");
    assert!(err.contains("notice before 1.2"), "{err}");
    assert!(!err.contains("writer@example.org"), "{err}");
    let p: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(p["input"]["files"], 1);
    assert!(p["input"]["excluded"]["restricted"].as_u64().unwrap() > 0);
    std::fs::remove_file(&out).unwrap();
    // Only the 1.1 capture: refused with the reason, nothing written.
    let (ok, _, err) = run(&[&old]);
    assert!(!ok && err.contains("notice before 1.2"), "{err}");
    assert!(!out.exists());
    let _ = std::fs::remove_dir_all(&root);
}
