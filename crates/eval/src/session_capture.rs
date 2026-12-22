//! Session captures (`docs/data/session-capture.md`, ADR 0038): one ZIP that
//! chains several Evaluate or capture runs under one consent block.
//!
//! The session manifest holds what a writer answers once (`device`, `input`,
//! `units`, `contributor`, `licence`, `publishable`) and lists its runs. Each
//! run is a directory `run-NN/` holding a single-run capture (words, maths,
//! multi-line or held-out line) whose `manifest.json` leaves those keys out.
//! [`expand`] checks the session and gives back, for each run, the files of
//! the equivalent single-run capture, its manifest completed with the shared
//! keys, so every reader checks and routes a run with its single-run rules.
//! The optional writer profile (`writer`, ADR 0042) is shared the same way.

use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The manifest keys a session states once for all its runs.
pub const SHARED: [&str; 6] = [
    "device",
    "input",
    "units",
    "contributor",
    "licence",
    "publishable",
];

/// Shared keys a session may leave out: the writer profile (ADR 0042). When
/// present it is stated once, here, and copied into every run; absent, the
/// runs have none ("not asked").
pub const OPTIONAL_SHARED: [&str; 1] = ["writer"];

/// The run kinds a session may hold, as named in `runs[].kind`: `words` is
/// the capture format without a `kind` key.
pub const KINDS: [&str; 4] = ["words", "math", "multiline", "line"];

/// Most runs in one session.
pub const MAX_RUNS: usize = 64;

/// One run of a session: its directory, kind and single-run files.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    /// `run-01`, `run-02`, … in session order.
    pub dir: String,
    /// One of [`KINDS`].
    pub kind: String,
    /// Samples the writer removed from this run before export (ink not kept).
    pub removed: u64,
    /// The run as a single-run capture: `manifest.json` (completed with the
    /// session's shared keys), `refs.tsv` and its InkML files, by bare name.
    pub files: BTreeMap<String, Vec<u8>>,
}

/// A checked session.
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    /// 16 lowercase hex digits, chosen by the page; links the runs' captures.
    pub id: String,
    /// Whole runs the writer removed before export (nothing of them is kept).
    pub removed_runs: u64,
    /// Samples the writer removed, those of removed runs included.
    pub removed_samples: u64,
    pub runs: Vec<Run>,
}

/// Whether a parsed `manifest.json` is a session manifest.
pub fn is_session(manifest: &Value) -> bool {
    manifest.get("kind").and_then(Value::as_str) == Some("session")
}

fn ensure(valid: bool, what: &str) -> Result<(), String> {
    if valid {
        Ok(())
    } else {
        Err(format!("invalid session {what}"))
    }
}

fn count(v: Option<&Value>) -> Option<u64> {
    v.and_then(Value::as_u64).filter(|n| *n <= 100_000)
}

/// Check a session ZIP's files (names as stored: `manifest.json` and
/// `run-NN/<name>`) and expand it into single-run captures. Errors name the
/// rule broken; a run's own content is left to its single-run reader.
pub fn expand(files: &BTreeMap<String, Vec<u8>>) -> Result<Session, String> {
    let text = files.get("manifest.json").ok_or("manifest.json missing")?;
    let manifest: Value =
        serde_json::from_slice(text).map_err(|e| format!("manifest.json: {e}"))?;
    let m = manifest.as_object().ok_or("manifest is not an object")?;
    ensure(is_session(&manifest), "kind")?;
    let known = ["version", "kind", "session", "removed", "runs"];
    ensure(
        m.keys().all(|k| {
            known.contains(&k.as_str())
                || SHARED.contains(&k.as_str())
                || OPTIONAL_SHARED.contains(&k.as_str())
        }),
        "manifest keys",
    )?;
    ensure(m.get("version") == Some(&Value::from(1)), "version")?;
    let id = m
        .get("session")
        .and_then(Value::as_str)
        .filter(|s| s.len() == 16 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .ok_or("invalid session id")?
        .to_string();
    for key in SHARED {
        ensure(m.contains_key(key), key)?;
    }
    let removed = m
        .get("removed")
        .and_then(Value::as_object)
        .ok_or("invalid session removed")?;
    ensure(
        removed.keys().all(|k| k == "runs" || k == "samples"),
        "removed",
    )?;
    let removed_runs = count(removed.get("runs")).ok_or("invalid session removed")?;
    let removed_samples = count(removed.get("samples")).ok_or("invalid session removed")?;
    let runs = m
        .get("runs")
        .and_then(Value::as_array)
        .ok_or("invalid session runs")?;
    ensure(!runs.is_empty() && runs.len() <= MAX_RUNS, "runs")?;

    // Every stored name is the manifest or a file of a listed run, one level deep.
    let dirs: Vec<String> = (1..=runs.len()).map(|i| format!("run-{i:02}")).collect();
    for name in files.keys() {
        if name == "manifest.json" {
            continue;
        }
        let (dir, file) = name.split_once('/').ok_or("invalid session file name")?;
        ensure(
            dirs.iter().any(|d| d == dir) && !file.is_empty() && !file.contains('/'),
            "file name",
        )?;
    }

    let mut out = Vec::new();
    let mut in_runs = 0u64;
    for (entry, dir) in runs.iter().zip(&dirs) {
        let e = entry.as_object().ok_or("invalid session run")?;
        ensure(
            e.keys()
                .all(|k| matches!(k.as_str(), "dir" | "kind" | "removed")),
            "run keys",
        )?;
        ensure(
            e.get("dir").and_then(Value::as_str) == Some(dir),
            "run directory",
        )?;
        let kind = e
            .get("kind")
            .and_then(Value::as_str)
            .filter(|k| KINDS.contains(k))
            .ok_or("invalid session run kind")?;
        let run_removed = match e.get("removed") {
            None => 0,
            v => count(v).ok_or("invalid session run removed")?,
        };
        in_runs += run_removed;
        let prefix = format!("{dir}/");
        let mut run_files: BTreeMap<String, Vec<u8>> = files
            .iter()
            .filter_map(|(n, b)| n.strip_prefix(&prefix).map(|f| (f.to_string(), b.clone())))
            .collect();
        let run_manifest = run_files
            .get("manifest.json")
            .ok_or_else(|| format!("{dir}: manifest.json missing"))?;
        let run_manifest: Value = serde_json::from_slice(run_manifest)
            .map_err(|e| format!("{dir}: manifest.json: {e}"))?;
        let mut r: Map<String, Value> = run_manifest
            .as_object()
            .cloned()
            .ok_or_else(|| format!("{dir}: manifest is not an object"))?;
        // The run states none of the shared keys: one consent for the session.
        if let Some(k) = SHARED
            .iter()
            .chain(&OPTIONAL_SHARED)
            .find(|k| r.contains_key(**k))
        {
            return Err(format!("{dir}: {k} belongs to the session manifest"));
        }
        let declared = match r.get("kind") {
            None => "words",
            Some(v) => v.as_str().unwrap_or(""),
        };
        if declared != kind {
            return Err(format!(
                "{dir}: run kind {kind} but manifest kind {declared}"
            ));
        }
        for key in SHARED {
            r.insert(key.into(), m[key].clone());
        }
        for key in OPTIONAL_SHARED {
            if let Some(v) = m.get(key) {
                r.insert(key.into(), v.clone());
            }
        }
        let completed = serde_json::to_vec(&Value::Object(r)).map_err(|e| e.to_string())?;
        run_files.insert("manifest.json".into(), completed);
        out.push(Run {
            dir: dir.clone(),
            kind: kind.into(),
            removed: run_removed,
            files: run_files,
        });
    }
    // Removed samples: those of the kept runs plus those of removed runs.
    ensure(removed_samples >= in_runs, "removed count")?;
    Ok(Session {
        id,
        removed_runs,
        removed_samples,
        runs: out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn session(manifest: Value, runs: &[(&str, Value)]) -> BTreeMap<String, Vec<u8>> {
        let mut files = BTreeMap::from([(
            "manifest.json".to_string(),
            manifest.to_string().into_bytes(),
        )]);
        for (dir, m) in runs {
            files.insert(format!("{dir}/manifest.json"), m.to_string().into_bytes());
            files.insert(format!("{dir}/refs.tsv"), b"id\tprompt\n".to_vec());
        }
        files
    }

    fn base() -> Value {
        json!({
            "version": 1, "kind": "session", "session": "0123456789abcdef",
            "device": "computer", "input": {"method": "mouse", "guessed": "mouse"},
            "units": {"X": "CSS px"}, "contributor": {"version": 1, "credit": "anonymous",
            "uses": {"evaluation": true, "training": false}},
            "licence": {"id": "CC-BY-4.0", "url": "u", "accepted": true}, "publishable": true,
            "removed": {"runs": 1, "samples": 3},
            "runs": [{"dir": "run-01", "kind": "words", "removed": 2}, {"dir": "run-02", "kind": "math"}],
        })
    }

    #[test]
    fn runs_expand_to_single_run_captures_with_the_shared_keys() {
        let files = session(
            base(),
            &[
                ("run-01", json!({"version": 2, "list": "fr", "samples": []})),
                (
                    "run-02",
                    json!({"version": 1, "kind": "math", "samples": []}),
                ),
            ],
        );
        let s = expand(&files).unwrap();
        assert_eq!(s.id, "0123456789abcdef");
        assert_eq!((s.removed_runs, s.removed_samples), (1, 3));
        assert_eq!(s.runs.len(), 2);
        assert_eq!((s.runs[0].kind.as_str(), s.runs[0].removed), ("words", 2));
        assert_eq!(s.runs[1].kind, "math");
        let m: Value = serde_json::from_slice(&s.runs[1].files["manifest.json"]).unwrap();
        assert_eq!(m["kind"], "math");
        assert_eq!(m["licence"]["id"], "CC-BY-4.0");
        assert_eq!(m["publishable"], true);
        assert!(s.runs[0].files.contains_key("refs.tsv"));
        assert!(!m.as_object().unwrap().contains_key("runs"));
        // No writer profile in the session: none in the runs.
        assert!(!m.as_object().unwrap().contains_key("writer"));
    }

    #[test]
    fn the_writer_profile_is_shared_once() {
        let runs = [
            ("run-01", json!({"version": 2, "list": "fr", "samples": []})),
            (
                "run-02",
                json!({"version": 1, "kind": "math", "samples": []}),
            ),
        ];
        let mut m = base();
        m["writer"] = json!({"version": 1, "handedness": "left"});
        let s = expand(&session(m, &runs)).unwrap();
        for run in &s.runs {
            let r: Value = serde_json::from_slice(&run.files["manifest.json"]).unwrap();
            assert_eq!(r["writer"], json!({"version": 1, "handedness": "left"}));
        }
        let mut stated = runs.clone();
        stated[0].1["writer"] = json!({"version": 1});
        let err = expand(&session(base(), &stated)).unwrap_err();
        assert!(err.contains("writer belongs to the session"), "{err}");
    }

    #[test]
    fn every_rule_is_enforced() {
        type Edit = fn(&mut Value, &mut Vec<(&'static str, Value)>);
        let runs = || {
            vec![
                ("run-01", json!({"version": 2, "list": "fr", "samples": []})),
                (
                    "run-02",
                    json!({"version": 1, "kind": "math", "samples": []}),
                ),
            ]
        };
        let cases: [(&str, Edit); 11] = [
            ("a shared key in a run", |_, r| {
                r[1].1["licence"] = json!({})
            }),
            ("a run kind that differs", |_, r| {
                r[1].1["kind"] = json!("multiline")
            }),
            ("a words run with a kind", |m, _| {
                m["runs"][0]["kind"] = json!("math")
            }),
            ("a nested session", |m, _| {
                m["runs"][1]["kind"] = json!("session")
            }),
            ("a wrong directory", |m, _| {
                m["runs"][1]["dir"] = json!("run-03")
            }),
            ("a bad id", |m, _| m["session"] = json!("ABC")),
            ("no licence", |m, _| {
                m.as_object_mut().unwrap().remove("licence");
            }),
            ("an unknown key", |m, _| m["note"] = json!("x")),
            ("no runs", |m, r| {
                m["runs"] = json!([]);
                r.clear();
            }),
            ("removed below the runs' removed", |m, _| {
                m["removed"]["samples"] = json!(1)
            }),
            ("a version 2", |m, _| m["version"] = json!(2)),
        ];
        for (name, edit) in cases {
            let (mut m, mut r) = (base(), runs());
            edit(&mut m, &mut r);
            assert!(expand(&session(m, &r)).is_err(), "{name} was accepted");
        }
        // A file outside the listed runs, or nested deeper.
        for extra in ["run-03/refs.tsv", "notes.txt", "run-01/a/b.inkml"] {
            let mut files = session(base(), &runs());
            files.insert(extra.into(), vec![]);
            assert!(expand(&files).is_err(), "{extra} was accepted");
        }
        // A run without its manifest.
        let mut files = session(base(), &runs());
        files.remove("run-02/manifest.json");
        assert!(expand(&files).is_err());
    }
}
