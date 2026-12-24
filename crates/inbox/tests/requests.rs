//! The consent register and `inkinbox request`, run as the maintainer would,
//! on synthetic captures in a private root outside the checkout. Fake
//! addresses only (example.org).
mod common;

use common::*;
use inkcommons_inbox::util;
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const WRITER: &str = "writer@example.org";
const OTHER: &str = "someone.else@example.org";
const SUBJECT: &str = "[InkCommons] Contribution – words – 2026-01-01";

struct Setup {
    dir: PathBuf,
    cfg: PathBuf,
}

impl Setup {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "inkinbox-req-{name}-{}",
            util::random_hex(6).unwrap()
        ));
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let cfg = dir.join("ingest.toml");
        fs::write(
            &cfg,
            format!(
                "private_root = \"{}\"\nrebuild_math = false\n",
                dir.join("private").display()
            ),
        )
        .unwrap();
        Self { dir, cfg }
    }

    fn root(&self) -> PathBuf {
        self.dir.join("private")
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_inkinbox"))
            .args(args)
            .arg("--config")
            .arg(&self.cfg)
            .env_remove("INKCOMMONS_PRIVATE")
            .env("USER", "tester")
            .output()
            .unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }

    /// Write a ZIP and ingest it with the sender's details.
    fn ingest(&self, name: &str, zip: &[u8], from: &str, received: &str, subject: &str) -> Value {
        let path = self.dir.join(name);
        fs::write(&path, zip).unwrap();
        let (code, out, err) = self.run(&[
            "ingest",
            path.to_str().unwrap(),
            "--from",
            from,
            "--received",
            received,
            "--subject",
            subject,
        ]);
        assert!(code == 0, "{out}{err}");
        serde_json::from_str(out.trim()).unwrap()
    }
}

/// Every file under a tree, with its bytes (no symbolic links).
fn files(dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        let m = fs::symlink_metadata(&p).unwrap();
        if m.is_dir() {
            files(&p, out);
        } else if m.is_file() {
            out.push((p.clone(), fs::read(&p).unwrap()));
        }
    }
}

/// Paths under the root whose name or content holds `needle`.
fn grep(root: &Path, needle: &str) -> Vec<String> {
    let mut all = Vec::new();
    files(root, &mut all);
    all.into_iter()
        .filter(|(p, b)| {
            p.to_string_lossy().contains(needle)
                || b.windows(needle.len()).any(|w| w == needle.as_bytes())
        })
        .map(|(p, _)| p.display().to_string())
        .collect()
}

/// Like [`grep`], for a folder name: not a prefix of a longer name
/// (`…-words-fr` in `…-words-fr-2`).
fn grep_whole(root: &Path, needle: &str) -> Vec<String> {
    let edge =
        |b: Option<&u8>| b.is_none_or(|b| !(b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_'));
    let hit = |hay: &[u8]| {
        (0..hay.len()).any(|i| {
            hay[i..].starts_with(needle.as_bytes())
                && edge(if i == 0 { None } else { hay.get(i - 1) })
                && edge(hay.get(i + needle.len()))
        })
    };
    let mut all = Vec::new();
    files(root, &mut all);
    all.into_iter()
        .filter(|(p, b)| hit(p.to_string_lossy().as_bytes()) || hit(b))
        .map(|(p, _)| p.display().to_string())
        .collect()
}

fn register(root: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(root.join("consent/register.json")).unwrap()).unwrap()
}

/// The whole word "word", not "words": capture ids end in `-words-fr`.
fn folder_of(report: &Value) -> String {
    report["destination"]
        .as_str()
        .unwrap()
        .rsplit('/')
        .next()
        .unwrap()
        .to_string()
}

#[test]
fn the_register_is_written_at_upload_and_kept_private() {
    let s = Setup::new("upload");
    let report = s.ingest(
        "a.zip",
        &words_zip(true, true, true, false),
        "  Writer@Example.ORG ",
        "2026-01-02",
        SUBJECT,
    );
    assert_eq!(report["status"], "accepted");
    assert!(report["consent_register"]["entry"]
        .as_str()
        .unwrap()
        .starts_with("r-"));
    let root = s.root();
    assert_eq!(util::mode(&root.join("consent")).unwrap(), 0o700);
    assert_eq!(
        util::mode(&root.join("consent/register.json")).unwrap(),
        0o600
    );
    let r = register(&root);
    let e = &r["entries"][0];
    assert_eq!(e["sender"], WRITER, "stored lowercase");
    assert_eq!(e["received"], "2026-01-02");
    assert_eq!(e["subject"], SUBJECT);
    assert_eq!(e["upload"]["sha256"], report["sha256"]);
    assert_eq!(e["captures"][0]["place"], report["destination"]);
    assert_eq!(e["choices"]["credit"], "named");
    assert_eq!(e["choices"]["name"], "Test Writer");
    assert_eq!(e["choices"]["training"], true);
    assert_eq!(e["history"][0]["event"], "recorded");
    // Never in the log, the index, the captures or the printed report.
    for path in ["ingest/log.jsonl", "ingest/words-index.jsonl"] {
        let text = fs::read_to_string(root.join(path)).unwrap();
        assert!(
            !text.contains("example.org") && !text.contains("Contribution"),
            "{path}"
        );
    }
    assert!(!report.to_string().contains("example.org"));
    assert_eq!(
        grep(&root.join("captures"), "example.org"),
        Vec::<String>::new()
    );

    // A bad address is refused before anything is filed.
    let path = s.dir.join("b.zip");
    fs::write(&path, words_zip(true, false, true, true)).unwrap();
    let (code, _, err) = s.run(&[
        "ingest",
        path.to_str().unwrap(),
        "--from",
        "writer at example",
    ]);
    assert_ne!(code, 0);
    assert!(err.contains("not an e-mail address"), "{err}");
    assert_eq!(fs::read_dir(root.join("captures")).unwrap().count(), 1);

    // A ZIP filed without its sender gets one later, once.
    let (code, out, _) = s.run(&["ingest", path.to_str().unwrap()]);
    assert_eq!(code, 0);
    let later: Value = serde_json::from_str(out.trim()).unwrap();
    assert!(later.get("consent_register").is_none());
    let sha = later["sha256"].as_str().unwrap();
    let (code, _, err) = s.run(&[
        "consent",
        "add",
        sha,
        "--from",
        OTHER,
        "--received",
        "2026-01-03",
    ]);
    assert_eq!(code, 0, "{err}");
    let (code, _, err) = s.run(&["consent", "add", sha, "--from", OTHER]);
    assert_ne!(code, 0);
    assert!(err.contains("already"), "{err}");
    assert_eq!(register(&root)["entries"].as_array().unwrap().len(), 2);
}

#[test]
fn session_zips_link_every_run_and_requests_find_them() {
    let s = Setup::new("session");
    let report = s.ingest("s.zip", &session_zip(), WRITER, "2026-01-02", SUBJECT);
    assert_eq!(report["status"], "session");
    let runs = report["runs"].as_array().unwrap();
    let r = register(&s.root());
    let captures = r["entries"][0]["captures"].as_array().unwrap();
    assert_eq!(captures.len(), runs.len());
    for run in runs {
        assert!(captures.iter().any(|c| c["place"] == run["destination"]));
    }
    // Found by address, or by date and subject.
    let (code, by_address, _) = s.run(&["request", "WRITER@example.org", "list"]);
    assert_eq!(code, 0);
    let (code, by_mail, _) = s.run(&[
        "request",
        "--date",
        "2026-01-02",
        "--subject",
        SUBJECT,
        "list",
    ]);
    assert_eq!(code, 0);
    assert_eq!(by_address, by_mail);
    for run in runs {
        assert!(
            by_address.contains(run["destination"].as_str().unwrap()),
            "{by_address}"
        );
    }
    let (code, _, err) = s.run(&["request", "nobody@example.org", "list"]);
    assert_ne!(code, 0);
    assert!(err.contains("no register entry"), "{err}");
}

#[test]
fn export_holds_the_zips_unchanged_and_an_access_report() {
    let s = Setup::new("export");
    let zip = words_zip(true, true, true, true);
    let report = s.ingest("a.zip", &zip, WRITER, "2026-01-02", SUBJECT);
    let out = s.dir.join("export");
    let (code, text, err) = s.run(&["request", WRITER, "export", out.to_str().unwrap()]);
    assert_eq!(code, 0, "{err}");
    assert!(text.contains("files written"));
    assert_eq!(util::mode(&out).unwrap(), 0o700);
    let mut all = Vec::new();
    files(&out, &mut all);
    assert_eq!(all.len(), 3, "the ZIP, access.json and samples.tsv");
    for (p, _) in &all {
        assert_eq!(util::mode(p).unwrap(), 0o600, "{}", p.display());
    }
    assert!(all.iter().any(|(_, b)| *b == zip), "the ZIP as received");
    let access: Value =
        serde_json::from_str(&fs::read_to_string(out.join("access.json")).unwrap()).unwrap();
    let e = &access["entries"][0];
    assert_eq!(e["sender"], WRITER);
    assert_eq!(e["choices"]["name"], "Test Writer");
    let cap = &e["captures"][0];
    assert_eq!(cap["place"], report["destination"]);
    assert_eq!(cap["samples"][0]["prompt"], "été");
    assert_eq!(cap["samples"][1]["reference"], "chats");
    assert_eq!(cap["samples"][1]["reading"]["text"], "chal");
    assert!(cap["stored_in"].to_string().contains("words index"));
    let tsv = fs::read_to_string(out.join("samples.tsv")).unwrap();
    assert_eq!(tsv.lines().count(), 3);
    assert!(tsv.contains("word-0002\tchat\tchats\tchal\t0.25"), "{tsv}");
    // A second export needs a new folder.
    let (code, _, err) = s.run(&["request", WRITER, "export", out.to_str().unwrap()]);
    assert_ne!(code, 0);
    assert!(err.contains("exists"));
}

#[test]
fn restrict_removes_training_routes_and_is_recorded_once() {
    let s = Setup::new("restrict");
    let report = s.ingest(
        "a.zip",
        &words_zip(true, true, true, false),
        WRITER,
        "2026-01-02",
        SUBJECT,
    );
    let id = folder_of(&report);
    // Volunteer words never train (dataset register): route the capture
    // under own-ink rules to exercise the restriction.
    let (code, _, err) = s.run(&["registry", "route", &id, "--route", "train"]);
    assert_ne!(code, 0);
    assert!(err.contains("inkcommons-volunteer-words-v1"), "{err}");
    s.config_line(&format!("own_captures = [\"{id}\"]"));
    let (code, _, err) = s.run(&["registry", "route", &id, "--route", "train"]);
    assert_eq!(code, 0, "{err}");
    let (_, list, _) = s.run(&["registry", "list", "--route", "train"]);
    assert_eq!(list.lines().count(), 2);

    // Dry run by default.
    let (code, out, _) = s.run(&["request", WRITER, "restrict"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("would exclude") && out.contains("Dry run"),
        "{out}"
    );
    assert_eq!(register(&s.root())["entries"][0]["restricted"], false);

    let (code, out, _) = s.run(&["request", WRITER, "restrict", "--confirm"]);
    assert_eq!(code, 0, "{out}");
    let (_, list, _) = s.run(&["registry", "list", "--route", "train"]);
    assert_eq!(list, "", "no training manifest selects it");
    let (_, restricted, _) = s.run(&["consent", "restricted"]);
    assert!(
        restricted.contains(&id) && !restricted.contains("example.org"),
        "{restricted}"
    );
    let (code, _, err) = s.run(&["registry", "route", &id, "--route", "train"]);
    assert_ne!(code, 0);
    assert!(err.contains("withdrew training"), "{err}");
    // Evaluation stays allowed.
    let (code, _, err) = s.run(&[
        "registry",
        "route",
        &id,
        "--route",
        "eval",
        "--split",
        "eval-private",
    ]);
    assert_eq!(code, 0, "{err}");

    let (code, out, _) = s.run(&["request", WRITER, "restrict", "--confirm"]);
    assert_eq!(code, 0);
    assert!(out.contains("restricted already"));
    let history = register(&s.root())["entries"][0]["history"].clone();
    assert_eq!(history.as_array().unwrap().len(), 2, "{history}");
    assert_eq!(history[1]["event"], "restricted");
}

#[test]
fn erase_leaves_nothing_but_a_proof_without_content() {
    let s = Setup::new("erase");
    let root = s.root();
    let mine = s.ingest(
        "a.zip",
        &words_zip(true, true, true, true),
        WRITER,
        "2026-01-02",
        SUBJECT,
    );
    let session = s.ingest(
        "s.zip",
        &session_zip(),
        WRITER,
        "2026-01-03",
        "[InkCommons] session",
    );
    let personal = s.ingest(
        "p.zip",
        &words_zip(false, false, false, false),
        WRITER,
        "2026-01-04",
        "x",
    );
    assert_eq!(personal["status"], "quarantined");
    // The other writer: anonymous, so their files never hold the name.
    let mut m = words_manifest(true, false, true, false);
    m["contributor"] = serde_json::json!({"version": 1, "credit": "anonymous",
        "uses": {"evaluation": true, "training": false}});
    let theirs = s.ingest("b.zip", &words_zip_from(&m), OTHER, "2026-01-02", SUBJECT);
    let id = folder_of(&mine);
    s.run(&["registry", "route", &id, "--route", "train"]);
    s.run(&[
        "registry",
        "route",
        &folder_of(&theirs),
        "--route",
        "eval",
        "--split",
        "eval-private",
    ]);
    // An analysis result next to the capture.
    let analysis = root.join("captures").join(&id).join("analysis/x");
    util::private_dir(&analysis).unwrap();
    fs::write(analysis.join("results.json"), "{\"samples\":{}}").unwrap();

    let mut ids: Vec<String> = vec![folder_of(&mine), folder_of(&personal)];
    let mut shas: Vec<String> = vec![
        mine["sha256"].as_str().unwrap().into(),
        personal["sha256"].as_str().unwrap().into(),
        session["sha256"].as_str().unwrap().into(),
    ];
    for run in session["runs"].as_array().unwrap() {
        ids.push(
            run["destination"]
                .as_str()
                .unwrap()
                .rsplit('/')
                .next()
                .unwrap()
                .into(),
        );
    }
    for row in fs::read_to_string(root.join("ingest/log.jsonl"))
        .unwrap()
        .lines()
    {
        let v: Value = serde_json::from_str(row).unwrap();
        if v["session"]["id"].is_string() {
            shas.push(v["sha256"].as_str().unwrap().into());
        }
    }

    // Dry run: nothing changes.
    let before = {
        let mut all = Vec::new();
        files(&root, &mut all);
        all
    };
    let (code, out, _) = s.run(&["request", WRITER, "erase"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("would erase") && out.contains("Dry run"),
        "{out}"
    );
    assert!(out.contains("[ ] Mailbox"), "{out}");
    let after = {
        let mut all = Vec::new();
        files(&root, &mut all);
        all
    };
    assert_eq!(before, after);

    let (code, out, err) = s.run(&["request", WRITER, "erase", "--confirm"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("register entry reduced"), "{out}");
    assert!(
        out.contains("[ ] Trained models") && !out.contains("Backups"),
        "{out}"
    );
    assert!(out.contains("[ ] Credits"), "a named credit: {out}");

    // Nothing left that names the erased captures or their writer.
    for needle in &ids {
        assert_eq!(grep_whole(&root, needle), Vec::<String>::new(), "{needle}");
    }
    for needle in shas
        .iter()
        .map(String::as_str)
        .chain([WRITER, "Test Writer"])
    {
        assert_eq!(grep(&root, needle), Vec::<String>::new(), "{needle}");
    }
    // The other writer's capture, rows and decision stay.
    assert!(root.join(theirs["destination"].as_str().unwrap()).is_dir());
    let log = fs::read_to_string(root.join("ingest/log.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 1);
    assert!(log.contains(theirs["sha256"].as_str().unwrap()));
    let registry = fs::read_to_string(root.join("registry.toml")).unwrap();
    assert!(registry.contains(&folder_of(&theirs)) && !registry.contains("train"));

    // The proof: hashes, no content.
    let record = fs::read_to_string(root.join("consent/erasures.jsonl")).unwrap();
    assert_eq!(record.lines().count(), 1);
    let proof: Value = serde_json::from_str(record.trim()).unwrap();
    assert_eq!(proof["verified"], true);
    assert_eq!(proof["reason"], "withdrawal");
    assert_eq!(proof["captures"].as_array().unwrap().len(), ids.len());
    assert_eq!(
        util::mode(&root.join("consent/erasures.jsonl")).unwrap(),
        0o600
    );
    // The reduced entries: dates, choices, scope and a keyed hash.
    let r = register(&root);
    let reduced: Vec<&Value> = r["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["erasure"].is_object())
        .collect();
    assert_eq!(reduced.len(), 3);
    for e in &reduced {
        assert!(
            e.get("sender").is_none() && e.get("subject").is_none() && e.get("upload").is_none()
        );
        assert_eq!(e["sender_hash"].as_str().unwrap().len(), 64);
        assert!(e["choices"].get("name").is_none());
        assert_eq!(e["captures"], serde_json::json!([]));
        assert!(e["received"].is_string());
        assert_eq!(e["erasure"]["scope"], "all");
    }
    let cfg = fs::read_to_string(&s.cfg).unwrap();
    assert!(cfg.contains("register_key = "));
    assert_eq!(util::mode(&s.cfg).unwrap(), 0o600);

    // A later request from the same address finds the proof; a second
    // erasure is a no-op.
    let (code, out, _) = s.run(&["request", WRITER, "list"]);
    assert_eq!(code, 0);
    assert_eq!(out.matches("ERASED").count(), 3, "{out}");
    let (code, out, _) = s.run(&["request", WRITER, "erase", "--confirm"]);
    assert_eq!(code, 0);
    assert!(out.contains("erased already"), "{out}");
    let record = fs::read_to_string(root.join("consent/erasures.jsonl")).unwrap();
    assert_eq!(record.lines().count(), 1);
}

#[test]
fn copies_outside_inkinbox_are_reported_and_block_the_reduction() {
    let s = Setup::new("leftover");
    let root = s.root();
    let mine = s.ingest(
        "a.zip",
        &words_zip(true, true, true, false),
        WRITER,
        "2026-01-02",
        SUBJECT,
    );
    // A kit copied one sample's ink to a work directory under the root.
    let zip = fs::read(s.dir.join("a.zip")).unwrap();
    let files = inkcommons_inbox::zip::read(&zip, &Default::default()).unwrap();
    let work = root.join("runs/kit");
    fs::create_dir_all(&work).unwrap();
    fs::write(work.join("c01-word-0001.inkml"), &files["word-0001.inkml"]).unwrap();

    let (code, out, _) = s.run(&["request", WRITER, "erase", "--confirm"]);
    assert_eq!(code, 3, "{out}");
    assert!(out.contains("runs/kit/c01-word-0001.inkml"), "{out}");
    let r = register(&root);
    assert_eq!(
        r["entries"][0]["sender"], WRITER,
        "not reduced until verified"
    );
    assert_eq!(
        r["entries"][0]["restricted"], true,
        "but blocked from training"
    );
    let proof: Value = serde_json::from_str(
        fs::read_to_string(root.join("consent/erasures.jsonl"))
            .unwrap()
            .trim(),
    )
    .unwrap();
    assert_eq!(proof["verified"], false);
    assert_eq!(proof["leftovers"], 1);
    assert!(!root.join(mine["destination"].as_str().unwrap()).exists());

    fs::remove_file(work.join("c01-word-0001.inkml")).unwrap();
    let (code, out, _) = s.run(&["request", WRITER, "erase", "--confirm"]);
    assert_eq!(code, 0, "{out}");
    assert!(register(&root)["entries"][0].get("sender").is_none());
    assert_eq!(
        grep(&root, mine["sha256"].as_str().unwrap()),
        Vec::<String>::new()
    );
}

#[test]
fn erase_removes_corpus_copies_in_the_checkout() {
    let s = Setup::new("corpus");
    // A stand-in checkout: only the folders inkinbox touches.
    let checkout = s.dir.join("checkout");
    let raw = checkout.join("data/raw/inkcommons-volunteer-math");
    let generated = checkout.join("data/generated/inkcommons-volunteer-math");
    fs::create_dir_all(&raw).unwrap();
    fs::create_dir_all(&generated).unwrap();
    let text = fs::read_to_string(&s.cfg).unwrap();
    fs::write(
        &s.cfg,
        format!("recognition_checkout = \"{}\"\n{text}", checkout.display()),
    )
    .unwrap();
    let zip = math_v1_zip();
    let report = s.ingest("m.zip", &zip, WRITER, "2026-01-02", SUBJECT);
    assert_eq!(report["status"], "accepted");
    let sha = report["sha256"].as_str().unwrap().to_string();
    // The copies intake makes in a real checkout.
    fs::write(raw.join(format!("{}.zip", &sha[..16])), &zip).unwrap();
    fs::write(raw.join("0123456789abcdef.zip"), math_v2_zip()).unwrap();
    fs::write(generated.join("manifest.json"), "{}").unwrap();

    let (code, out, _) = s.run(&["request", WRITER, "erase"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("data/raw/inkcommons-volunteer-math: would erase 1 ZIP(s)"),
        "{out}"
    );
    assert!(raw.join(format!("{}.zip", &sha[..16])).exists());

    let (code, out, _) = s.run(&["request", WRITER, "erase", "--confirm"]);
    assert_eq!(code, 0, "{out}");
    assert!(!raw.join(format!("{}.zip", &sha[..16])).exists());
    assert!(
        raw.join("0123456789abcdef.zip").exists(),
        "other writers stay"
    );
    assert!(
        !generated.exists(),
        "the corpus built with the erased ZIP is gone"
    );
    assert!(
        out.contains("[ ] data/generated/inkcommons-volunteer-math was erased: rebuild it"),
        "{out}"
    );
}

impl Setup {
    /// Add a top-level key to the configuration.
    fn config_line(&self, line: &str) {
        let text = fs::read_to_string(&self.cfg).unwrap();
        fs::write(&self.cfg, format!("{line}\n{text}")).unwrap();
    }
}

#[test]
fn the_notice_version_comes_from_the_configuration_and_can_be_corrected() {
    let s = Setup::new("notice");
    s.config_line("notice = \"1.0\"");
    s.ingest(
        "a.zip",
        &words_zip(true, true, true, false),
        WRITER,
        "2026-01-02",
        SUBJECT,
    );
    let path = s.dir.join("b.zip");
    fs::write(&path, words_zip(true, false, true, true)).unwrap();
    let (code, out, err) = s.run(&[
        "ingest",
        path.to_str().unwrap(),
        "--from",
        OTHER,
        "--notice",
        "0.9",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    let r = register(&s.root());
    assert_eq!(
        r["entries"][0]["notice"], "1.0",
        "default from the configuration"
    );
    assert_eq!(r["entries"][1]["notice"], "0.9", "--notice wins");
    let id = r["entries"][1]["id"].as_str().unwrap().to_string();
    let sha = r["entries"][1]["upload"]["sha256"]
        .as_str()
        .unwrap()
        .to_string();

    // Correct it later, by entry id or by the ZIP's SHA-256.
    let (code, out, err) = s.run(&["consent", "notice", &id, "1.0"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("0.9 -> 1.0"), "{out}");
    let (code, _, err) = s.run(&["consent", "notice", &sha, "1.0"]);
    assert_ne!(code, 0);
    assert!(err.contains("already"), "{err}");
    let (code, _, err) = s.run(&["consent", "notice", &sha, "not a version"]);
    assert_ne!(code, 0, "{err}");
    let e = &register(&s.root())["entries"][1];
    assert_eq!(e["notice"], "1.0");
    let last = e["history"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["event"], "notice");
    assert_eq!(last["detail"], "0.9 -> 1.0");
    assert!(last["at"].as_str().unwrap().ends_with('Z'));

    // A malformed default stops inkinbox.
    s.config_line("notice = \"1 0\"");
    let (code, _, err) = s.run(&["consent", "restricted"]);
    assert_ne!(code, 0);
    assert!(err.contains("notice"), "{err}");
}

#[test]
fn terms_list_old_contributions_and_purge_old_proofs() {
    let s = Setup::new("terms");
    // One writer: an old contribution and a recent one, so not due.
    s.ingest(
        "a.zip",
        &words_zip(true, true, true, false),
        WRITER,
        "2020-01-02",
        SUBJECT,
    );
    s.ingest(
        "b.zip",
        &words_zip(true, false, true, true),
        WRITER,
        "2026-01-02",
        SUBJECT,
    );
    // Another writer with one old contribution only: due.
    let mut m = words_manifest(true, false, true, false);
    m["contributor"] = serde_json::json!({"version": 1, "credit": "anonymous",
        "uses": {"evaluation": true, "training": false}});
    s.ingest("c.zip", &words_zip_from(&m), OTHER, "2020-01-02", SUBJECT);
    let r = register(&s.root());
    let old_other = r["entries"][2]["id"].as_str().unwrap().to_string();

    let (code, out, _) = s.run(&["consent", "terms", "--today", "2027-06-01"]);
    assert_eq!(code, 0);
    assert!(
        out.contains(&old_other) && out.contains("--reason expiry"),
        "{out}"
    );
    assert_eq!(
        out.matches("[ ]").count(),
        1,
        "the first writer's last contribution is recent: {out}"
    );
    let (_, later, _) = s.run(&["consent", "terms", "--today", "2029-06-01"]);
    assert_eq!(later.matches("[ ]").count(), 3, "{later}");

    // Erase the other writer, then purge the proof five years later.
    let (code, out, _) = s.run(&[
        "request",
        "--entry",
        &old_other,
        "erase",
        "--reason",
        "expiry",
        "--confirm",
    ]);
    assert_eq!(code, 0, "{out}");
    let (_, out, _) = s.run(&["consent", "terms", "--today", "2027-06-01"]);
    assert!(!out.contains("would purge"), "{out}");
    let before = fs::read_to_string(s.root().join("consent/register.json")).unwrap();
    let (code, out, _) = s.run(&["consent", "terms", "--today", "2040-01-01"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("would purge") && out.contains("Dry run"),
        "{out}"
    );
    assert_eq!(
        before,
        fs::read_to_string(s.root().join("consent/register.json")).unwrap()
    );
    let (code, out, _) = s.run(&["consent", "terms", "--today", "2040-01-01", "--confirm"]);
    assert_eq!(code, 0, "{out}");
    let r = register(&s.root());
    assert_eq!(r["entries"].as_array().unwrap().len(), 2);
    assert!(!fs::read_to_string(s.root().join("consent/register.json"))
        .unwrap()
        .contains(&old_other));
    let records = fs::read_to_string(s.root().join("consent/erasures.jsonl")).unwrap();
    assert_eq!(
        records.lines().count(),
        1,
        "only the trace of the purge: {records}"
    );
    assert!(records.contains("\"purge\""));
    let (_, out, _) = s.run(&["consent", "terms", "--today", "2040-01-01", "--confirm"]);
    assert!(!out.contains("purged"), "idempotent: {out}");
}

#[test]
fn rename_updates_the_register_and_notes_never_the_zip() {
    let s = Setup::new("rename");
    let zip = words_zip(true, true, true, false);
    let report = s.ingest("a.zip", &zip, WRITER, "2026-01-02", SUBJECT);
    let dir = s.root().join(report["destination"].as_str().unwrap());
    let consent_md = || fs::read_to_string(dir.join("CONSENT.md")).unwrap();
    let before = consent_md();
    assert!(before.contains("\"Test Writer\""));

    let (code, out, _) = s.run(&["request", WRITER, "rename", "Other Writer"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("Dry run") && out.contains("never changed"),
        "{out}"
    );
    assert_eq!(consent_md(), before);

    let (code, out, _) = s.run(&["request", WRITER, "rename", "Other Writer", "--confirm"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("manifest.json keeps the original credit"),
        "{out}"
    );
    let after = consent_md();
    assert!(
        after.contains("\"Other Writer\"") && !after.contains("Test Writer"),
        "{after}"
    );
    assert_eq!(after.lines().count(), before.lines().count());
    assert_eq!(util::mode(&dir.join("CONSENT.md")).unwrap(), 0o600);
    let stored = fs::read(dir.join(report["file"].as_str().unwrap())).unwrap();
    assert_eq!(stored, zip, "the received ZIP is byte-identical");
    let e = &register(&s.root())["entries"][0];
    assert_eq!(e["choices"]["name"], "Other Writer");
    let last = e["history"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["event"], "credit");
    assert!(
        !last.to_string().contains("Writer\""),
        "no name in the history: {last}"
    );

    let (code, _, _) = s.run(&["request", WRITER, "rename", "--anonymous", "--confirm"]);
    assert_eq!(code, 0);
    let anon = consent_md();
    assert!(
        anon.contains("Writer credit: anonymous") && !anon.contains("Other Writer"),
        "{anon}"
    );
    let e = &register(&s.root())["entries"][0];
    assert_eq!(e["choices"]["credit"], "anonymous");
    assert!(e["choices"].get("name").is_none());
    let (_, out, _) = s.run(&["request", WRITER, "rename", "--anonymous", "--confirm"]);
    assert!(out.contains("already anonymous"), "{out}");
    let (code, _, err) = s.run(&["request", WRITER, "rename", "two\nlines"]);
    assert_ne!(code, 0, "{err}");
}

#[test]
fn input_corrections_keep_the_zip_and_show_both_values() {
    let s = Setup::new("correct");
    let zip = words_zip(true, true, true, false);
    let report = s.ingest("a.zip", &zip, WRITER, "2026-01-02", SUBJECT);
    let id = folder_of(&report);
    let dir = s.root().join("captures").join(&id);
    let (code, _, err) = s.run(&["registry", "correct", &id, "--input", "pen-tablet"]);
    assert_ne!(code, 0);
    assert!(err.contains("--note"), "{err}");
    let (code, _, err) = s.run(&[
        "registry", "correct", &id, "--input", "quill", "--note", "x",
    ]);
    assert_ne!(code, 0);
    assert!(err.contains("unknown input method"), "{err}");
    let (code, out, err) = s.run(&[
        "registry",
        "correct",
        &id,
        "--input",
        "pen-tablet",
        "--note",
        "declared by the writer by e-mail",
    ]);
    assert_eq!(code, 0, "{err}");
    let c: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(c["original"], "stylus-screen");
    assert_eq!(c["value"], "pen-tablet");
    let (code, _, err) = s.run(&[
        "registry",
        "correct",
        &id,
        "--input",
        "pen-tablet",
        "--note",
        "again",
    ]);
    assert_ne!(code, 0);
    assert!(err.contains("already"), "{err}");

    // The ZIP is unchanged, the generated note says it.
    let stored = fs::read(dir.join(report["file"].as_str().unwrap())).unwrap();
    assert_eq!(stored, zip);
    let note = fs::read_to_string(dir.join("CONSENT.md")).unwrap();
    assert!(
        note.contains("Input method: stylus-screen"),
        "the original line stays"
    );
    assert!(
        note.contains("input method pen-tablet, declared by the writer"),
        "{note}"
    );
    let registry = fs::read_to_string(s.root().join("registry.toml")).unwrap();
    assert!(registry.contains("[[correction]]"), "{registry}");
    // Reports: the words index and the access export.
    let index = fs::read_to_string(s.root().join("ingest/words-index.jsonl")).unwrap();
    let row: Value = serde_json::from_str(index.lines().next().unwrap()).unwrap();
    assert_eq!(row["input"], "pen-tablet");
    assert_eq!(row["input_recorded"], "stylus-screen");
    let out = s.dir.join("export");
    let (code, _, _) = s.run(&["request", WRITER, "export", out.to_str().unwrap()]);
    assert_eq!(code, 0);
    let access: Value =
        serde_json::from_str(&fs::read_to_string(out.join("access.json")).unwrap()).unwrap();
    let input = &access["entries"][0]["captures"][0]["input"];
    assert_eq!(input["method"], "pen-tablet");
    assert_eq!(input["recorded"], "stylus-screen");

    // An erasure takes the correction with it.
    let (code, out, _) = s.run(&["request", WRITER, "erase", "--confirm"]);
    assert_eq!(code, 0, "{out}");
    let registry = fs::read_to_string(s.root().join("registry.toml")).unwrap();
    assert!(!registry.contains("correction"), "{registry}");
}
