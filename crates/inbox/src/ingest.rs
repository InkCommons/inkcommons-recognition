//! Classify a capture ZIP, file it in the private store and feed the corpora.
//!
//! Layout under the private root:
//!
//! ```text
//! captures/<date>-<kind>-<set>[-n]/   accepted ZIP, SHA256SUMS, CONSENT.md (mode 700)
//! ingest/quarantine/<date>-<kind>-<sha16>/   personal and unlicensed ZIPs, NOTE.md
//! ingest/log.jsonl                    one line per ZIP: the report (a session
//!                                     ZIP: one line per run, then one for the session)
//! ingest/words-index.jsonl            accepted word samples, rebuilt after each words ZIP
//! ingest/tmp/                         uploads before validation
//! ```
use crate::capture::{self, Capture, Kind};
use crate::util;
use crate::zip::{self, Limits};
use inkcommons_eval::session_capture;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const MATH_DATASET: &str = "inkcommons-volunteer-math";
pub const MULTILINE_DATASET: &str = "inkcommons-volunteer-multiline";

/// Everything an ingest needs. Built from the configuration.
#[derive(Clone, Debug)]
pub struct Context {
    pub private_root: PathBuf,
    pub checkout: Option<PathBuf>,
    pub rebuild_math: bool,
    pub limits: Limits,
    /// Fixed date for tests; today (UTC) otherwise.
    pub date: Option<String>,
    /// Capture ids (or folders) of the maintainer's own ink: private
    /// evaluation and training allowed, never published (`own_captures`).
    pub own_captures: Vec<String>,
}

impl Context {
    pub fn new(private_root: PathBuf) -> Self {
        Self {
            private_root,
            checkout: None,
            rebuild_math: true,
            limits: Limits::default(),
            date: None,
            own_captures: Vec::new(),
        }
    }

    pub fn captures(&self) -> PathBuf {
        self.private_root.join("captures")
    }

    pub fn ingest_dir(&self) -> PathBuf {
        self.private_root.join("ingest")
    }

    pub fn log(&self) -> PathBuf {
        self.ingest_dir().join("log.jsonl")
    }

    pub fn tmp(&self) -> PathBuf {
        self.ingest_dir().join("tmp")
    }

    pub fn words_index(&self) -> PathBuf {
        self.ingest_dir().join("words-index.jsonl")
    }

    fn quarantine(&self) -> PathBuf {
        self.ingest_dir().join("quarantine")
    }

    pub(crate) fn today(&self) -> (String, String) {
        let (date, time) = util::now();
        (self.date.clone().unwrap_or(date), time)
    }

    /// Create the private directories with mode 700.
    pub fn prepare(&self) -> Result<(), String> {
        for dir in [self.captures(), self.quarantine(), self.tmp()] {
            util::private_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        Ok(())
    }
}

/// A safe file name for the stored copy: the uploader's name if plain.
pub fn stored_name(original: &str) -> String {
    let base = original.rsplit(['/', '\\']).next().unwrap_or_default();
    let ok = (5..=100).contains(&base.len())
        && base.ends_with(".zip")
        && !base.starts_with('.')
        && base
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if ok {
        base.to_string()
    } else {
        "capture.zip".to_string()
    }
}

pub(crate) fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Every ZIP already filed: SHA-256 to the folder holding it.
pub(crate) fn known(ctx: &Context) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for (dir, prefix) in [
        (ctx.captures(), "captures"),
        (ctx.quarantine(), "ingest/quarantine"),
    ] {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(sums) = fs::read_to_string(entry.path().join("SHA256SUMS")) else {
                continue;
            };
            for line in sums.lines() {
                if let Some((sum, _)) = line.split_once("  ") {
                    map.entry(sum.to_string()).or_insert_with(|| {
                        format!("{prefix}/{}", entry.file_name().to_string_lossy())
                    });
                }
            }
        }
    }
    for entry in read_log(ctx) {
        if let (Some(sum), Some(folder)) = (entry["sha256"].as_str(), entry["destination"].as_str())
        {
            map.entry(sum.to_string())
                .or_insert_with(|| folder.to_string());
        }
    }
    map
}

/// The ingest log, oldest first. Unreadable lines are skipped.
pub fn read_log(ctx: &Context) -> Vec<Value> {
    fs::read_to_string(ctx.log())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Create `<base>`, or `<base>-2`, `-3`… if taken. Never reuses a folder.
pub(crate) fn new_folder(parent: &Path, base: &str) -> Result<(PathBuf, String), String> {
    for n in 1..1000 {
        let name = if n == 1 {
            base.to_string()
        } else {
            format!("{base}-{n}")
        };
        let path = parent.join(&name);
        match util::new_private_dir(&path) {
            Ok(()) => return Ok((path, name)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    Err("too many folders with the same name".into())
}

fn percent(cer: f64) -> String {
    format!("{:.1}%", cer * 100.0)
}

fn uses_text(c: &Capture) -> &'static str {
    match (c.evaluation, c.training) {
        (true, true) => "evaluation and training",
        (true, false) => "evaluation only",
        _ => "none (personal export)",
    }
}

fn input_text(c: &Capture) -> String {
    match (&*c.input, &c.guessed) {
        ("unknown", _) => "unknown (not recorded in this ZIP)".into(),
        (m, Some(g)) if g == m => format!("{m} (the page guessed the same)"),
        (m, Some(g)) => format!("{m} (the page guessed {g})"),
        (m, None) => m.into(),
    }
}

/// The CONSENT.md of a filed ZIP, in the style of the existing folders.
fn consent(c: &Capture, zip: &str, sum: &str, date: &str, user: &str, status: &str) -> String {
    let title = match (c.kind, &c.run) {
        (Kind::Math, _) => "Maths capture".to_string(),
        (Kind::Multiline, _) => "Multi-line capture".to_string(),
        (Kind::Line, _) => "Held-out line capture".to_string(),
        (Kind::Words, Some(r)) => format!("Evaluate-page export ({} set)", r.set),
        (Kind::Words, None) => "Word capture".to_string(),
    };
    let credit = match &c.name {
        Some(name) => {
            format!("named, \"{name}\" as in manifest.json (private: consent register only)")
        }
        None => "anonymous (\"InkCommons volunteers\")".into(),
    };
    let mut lines = vec![
        format!("# {title}, {date}"),
        String::new(),
        format!("- Status: {status}, ingested by inkinbox on {date}. Uploaded by: {user}."),
        format!("- File: {zip}, SHA-256 {sum}."),
        format!("- Writer credit: {credit}."),
    ];
    let samples = match c.kind {
        Kind::Math => format!(
            "- {} formulas, {} confirmed per formula. Prompt list {} (split {}), device \"{}\".",
            c.samples.len(),
            c.confirmed(),
            c.list,
            c.split.unwrap_or("?"),
            c.device
        ),
        Kind::Multiline => format!(
            "- {} texts, {} confirmed per text. Prompt list {}, language {} ({} on test prompts), device \"{}\". Evaluation only, never training.",
            c.samples.len(),
            c.confirmed(),
            c.list,
            c.language,
            c.samples.iter().filter(|s| s.split == Some("test")).count(),
            c.device
        ),
        Kind::Line => format!(
            "- {} lines, {} confirmed per line. Prompt list {} (split {}), device \"{}\". Evaluation only, never training; private.",
            c.samples.len(),
            c.confirmed(),
            c.list,
            if c.split == Some("test") { "test" } else { "dev" },
            c.device
        ),
        Kind::Words => format!(
            "- {} samples, list \"{}\", language {}, device \"{}\", manifest v{}.",
            c.samples.len(),
            c.list,
            c.language,
            c.device,
            c.manifest_version
        ),
    };
    lines.push(samples);
    // Maths readings by the Evaluate page's model, when it recorded them.
    let read: Vec<(u64, f64)> = c.samples.iter().filter_map(|s| s.reading).collect();
    if c.kind == Kind::Math && !read.is_empty() {
        lines.push(format!(
            "- Model readings: {} of {} formulas, {} exact (LaTeX tokens).",
            read.len(),
            c.samples.len(),
            read.iter().filter(|r| r.0 == 0).count()
        ));
    }
    lines.push(format!(
        "- Licence: {}. publishable = {}.",
        if c.licence {
            "CC BY 4.0, accepted on the page"
        } else {
            "none accepted"
        },
        c.publishable
    ));
    lines.push(format!("- Uses ticked: {}.", uses_text(c)));
    lines.push(format!("- Input method: {}.", input_text(c)));
    if let Some(r) = &c.run {
        lines.push(format!(
            "- Run summary in manifest: {}/{} exact, CER {}, set {}.",
            r.exact,
            r.count,
            percent(r.cer),
            r.set
        ));
    }
    if let Some((lo, hi)) = c.pressure {
        lines.push(format!("- Pressure range in the ink: {lo}–{hi}."));
    }
    lines.push(
        "- Publication (repository or Hugging Face Hub) needs a separate explicit go from the \
         maintainer."
            .into(),
    );
    lines.join("\n") + "\n"
}

/// Pressure to four decimals, without f32 noise.
fn round(x: f32) -> f64 {
    (f64::from(x) * 1e4).round() / 1e4
}

fn summary(c: &Capture) -> Value {
    json!({
        "kind": c.kind.as_str(),
        "manifest_version": c.manifest_version,
        "list": c.list,
        "set": c.set_name(),
        "split": c.split,
        "language": c.language,
        "device": c.device,
        "samples": c.samples.len(),
        "confirmed": c.confirmed(),
        "uses": {"evaluation": c.evaluation, "training": c.training},
        "licence": c.licence,
        "publishable": c.publishable,
        "credit": c.credit,
        "input": c.input,
        "guessed": c.guessed,
        "run": c.run.as_ref().map(|r| json!({"set": r.set, "count": r.count, "exact": r.exact, "cer": r.cer})),
        "pressure": c.pressure.map(|(lo, hi)| json!({"min": round(lo), "max": round(hi)})),
        // Strokes reported as mouse with a pen's pressure (capture::pen_pressure).
        "pen_as_mouse_strokes": c.pen_as_mouse,
        // Optional writer profile (ADR 0042); absent when not asked.
        "writer": c.writer.as_ref().map(|w| w.to_json()),
    })
}

/// How a valid capture is handled.
pub fn classify(c: &Capture) -> Result<(), String> {
    if !c.evaluation && !c.training {
        return Err("personal export: no use ticked".into());
    }
    if !c.licence {
        return Err("uses ticked without the CC BY 4.0 licence: not a contribution".into());
    }
    Ok(())
}

/// Ingest one ZIP file. `original` is the uploader's file name, `user` who
/// uploaded it. Returns the JSON report, also appended to the log.
pub fn ingest_file(ctx: &Context, path: &Path, original: &str, user: &str) -> Value {
    let bytes = match read_limited(path, ctx.limits.max_zip) {
        Ok(b) => b,
        Err(e) => {
            return finish(
                ctx,
                json!({"file": stored_name(original), "status": "rejected",
                                       "reasons": [e], "uploaded_by": user}),
            )
        }
    };
    ingest_bytes(ctx, &bytes, original, user)
}

pub fn read_limited(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path).map_err(|e| format!("cannot read the file: {e}"))?;
    let len = file.metadata().map_err(|e| e.to_string())?.len();
    if len > max {
        return Err(format!("ZIP larger than {max} bytes"));
    }
    let mut bytes = Vec::with_capacity(len as usize);
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max {
        return Err(format!("ZIP larger than {max} bytes"));
    }
    Ok(bytes)
}

pub(crate) fn finish(ctx: &Context, mut report: Value) -> Value {
    let (_, time) = ctx.today();
    report["at"] = json!(time);
    if let Err(e) = ctx.prepare().and_then(|()| {
        util::append_line(&ctx.log(), &report.to_string()).map_err(|e| e.to_string())
    }) {
        report["log_error"] = json!(e);
    }
    report
}

/// Ingest the bytes of one ZIP.
pub fn ingest_bytes(ctx: &Context, bytes: &[u8], original: &str, user: &str) -> Value {
    let name = stored_name(original);
    let sum = sha256(bytes);
    let report = json!({"file": name, "sha256": sum, "uploaded_by": user, "reasons": []});
    let reject = |mut report: Value, reasons: Vec<String>| {
        report["status"] = json!("rejected");
        report["reasons"] = json!(reasons);
        finish(ctx, report)
    };
    if let Err(e) = ctx.prepare() {
        return reject(report, vec![e]);
    }
    if let Some(folder) = known(ctx).get(&sum) {
        return reject(
            report,
            vec![format!("duplicate: the same ZIP is already in {folder}")],
        );
    }
    let files = match zip::read(bytes, &ctx.limits) {
        Ok(f) => f,
        Err(e) => return reject(report, vec![e]),
    };
    let session = files
        .get("manifest.json")
        .and_then(|m| serde_json::from_slice::<Value>(m).ok())
        .is_some_and(|m| session_capture::is_session(&m));
    if session {
        return ingest_session(ctx, &files, report, &name, &sum, user);
    }
    let capture = match capture::parse(&files) {
        Ok(c) => c,
        Err(e) => return reject(report, vec![format!("invalid capture: {e}")]),
    };
    let report = file_capture(ctx, report, &capture, bytes, &name, &sum, user, None);
    if report["status"] == "rejected" {
        return finish(ctx, report);
    }
    after_filing(ctx, finish(ctx, report), &capture)
}

/// File one valid capture: accepted or quarantined, with its consent note and,
/// for a session run, its `SESSION.json`. Feeds the corpus of an accepted
/// maths or multi-line capture. The report is not logged yet.
#[allow(clippy::too_many_arguments)]
fn file_capture(
    ctx: &Context,
    mut report: Value,
    capture: &Capture,
    bytes: &[u8],
    name: &str,
    sum: &str,
    user: &str,
    session: Option<&Value>,
) -> Value {
    if let (Value::Object(r), Value::Object(s)) = (&mut report, summary(capture)) {
        r.extend(s);
    }
    let (date, _) = ctx.today();
    let kind = capture.kind.as_str();
    let filed = match classify(capture) {
        Ok(()) => {
            report["status"] = json!("accepted");
            let base = format!("{date}-{kind}-{}", folder_set(capture));
            file(
                &ctx.captures(),
                &base,
                capture,
                bytes,
                name,
                sum,
                &date,
                user,
                "accepted",
                session,
            )
            .map(|f| format!("captures/{f}"))
        }
        Err(reason) => {
            report["status"] = json!("quarantined");
            report["reasons"] = json!([reason]);
            let base = format!("{date}-{kind}-{}", &sum[..16]);
            file(
                &ctx.quarantine(),
                &base,
                capture,
                bytes,
                name,
                sum,
                &date,
                user,
                &format!("quarantined ({reason}); not ingested, the maintainer decides"),
                session,
            )
            .map(|f| format!("ingest/quarantine/{f}"))
        }
    };
    match filed {
        Ok(folder) => report["destination"] = json!(folder),
        Err(e) => {
            report["status"] = json!("rejected");
            report["reasons"] = json!([format!("could not file the ZIP: {e}")]);
            return report;
        }
    }
    if report["status"] == "accepted" {
        report["corpus"] = match capture.kind {
            Kind::Math => feed_math(ctx, bytes, sum),
            Kind::Multiline => feed_multiline(ctx, bytes, sum),
            // Held-out line captures stay private: no corpus.
            Kind::Line => Value::Null,
            Kind::Words => Value::Null,
        };
    }
    report
}

/// After a logged words capture: refresh the words index.
fn after_filing(ctx: &Context, report: Value, capture: &Capture) -> Value {
    if report["status"] == "accepted" && capture.kind == Kind::Words {
        let mut report = report;
        report["corpus"] = match refresh_words_index(ctx) {
            Ok(n) => json!({"words_index": "refreshed", "rows": n}),
            Err(e) => json!({"words_index": "error", "error": e}),
        };
        return report;
    }
    report
}

/// A session ZIP (docs/data/session-capture.md, ADR 0038): every run is
/// checked first, as the single-run capture it stands for; one invalid run
/// rejects the whole session and nothing is filed. Then each run is filed
/// as its own capture, with its single-run rules (accepted, or quarantined
/// as a personal or unlicensed export), named `session-<id>-run-NN.zip`, and
/// linked to the session by `SESSION.json`. The log gets one line per run,
/// then a session line (status `session`, not counted as a capture).
fn ingest_session(
    ctx: &Context,
    files: &BTreeMap<String, Vec<u8>>,
    mut report: Value,
    name: &str,
    sum: &str,
    user: &str,
) -> Value {
    let reject = |mut report: Value, reason: String| {
        report["status"] = json!("rejected");
        report["reasons"] = json!([reason]);
        finish(ctx, report)
    };
    report["kind"] = json!("session");
    let session = match session_capture::expand(files) {
        Ok(s) => s,
        Err(e) => return reject(report, format!("invalid session capture: {e}")),
    };
    report["session"] = json!(session.id);
    // Each run as the single-run ZIP it stands for, checked before filing any.
    let known = known(ctx);
    let mut runs = Vec::new();
    for run in &session.runs {
        let mut entries: Vec<(&str, &[u8])> = run
            .files
            .iter()
            .filter(|(n, _)| n.ends_with(".inkml"))
            .map(|(n, b)| (n.as_str(), b.as_slice()))
            .collect();
        for last in ["refs.tsv", "manifest.json"] {
            if let Some(b) = run.files.get(last) {
                entries.push((last, b.as_slice()));
            }
        }
        let bytes = zip::write(&entries);
        let capture = match capture::parse(&run.files) {
            Ok(c) => c,
            Err(e) => return reject(report, format!("{}: invalid capture: {e}", run.dir)),
        };
        let run_sum = sha256(&bytes);
        if let Some(folder) = known.get(&run_sum) {
            return reject(
                report,
                format!(
                    "{}: duplicate: the same run is already in {folder}",
                    run.dir
                ),
            );
        }
        runs.push((run, bytes, run_sum, capture));
    }
    let count = runs.len();
    let mut filed = Vec::new();
    for (i, (run, bytes, run_sum, capture)) in runs.into_iter().enumerate() {
        let run_name = format!("session-{}-{}.zip", session.id, run.dir);
        let link = json!({
            "version": 1, "session": session.id, "run": run.dir, "index": i + 1, "runs": count,
            "kind": run.kind, "removed": run.removed,
            "source": {"file": name, "sha256": sum},
        });
        let run_report = json!({"file": run_name, "sha256": run_sum, "uploaded_by": user, "reasons": [],
            "session": {"id": session.id, "run": run.dir, "index": i + 1, "runs": count}});
        let run_report = file_capture(
            ctx,
            run_report,
            &capture,
            &bytes,
            &run_name,
            &run_sum,
            user,
            Some(&link),
        );
        let run_report = after_filing(ctx, finish(ctx, run_report), &capture);
        filed.push(
            json!({"run": run.dir, "kind": run.kind, "status": run_report["status"],
            "destination": run_report["destination"], "reasons": run_report["reasons"]}),
        );
    }
    report["status"] = json!("session");
    report["runs"] = json!(filed);
    report["removed"] = json!({"runs": session.removed_runs,
        "samples": session.removed_samples});
    // The first filed run: where a second upload of the same ZIP is pointed.
    if let Some(first) = filed.iter().find_map(|r| r["destination"].as_str()) {
        report["destination"] = json!(first);
    }
    finish(ctx, report)
}

/// Set part of the folder name: the run's set or the list (`fr`, `en`,
/// `custom`) for words, `v1` or `v2` for maths.
fn folder_set(c: &Capture) -> String {
    match c.kind {
        Kind::Math => c.list.trim_start_matches("math-").to_string(),
        Kind::Multiline => c.list.trim_start_matches("multiline-").to_string(),
        Kind::Line => c.list.trim_start_matches("line-").to_string(),
        Kind::Words => c.set_name(),
    }
}

#[allow(clippy::too_many_arguments)]
fn file(
    parent: &Path,
    base: &str,
    c: &Capture,
    bytes: &[u8],
    name: &str,
    sum: &str,
    date: &str,
    user: &str,
    status: &str,
    session: Option<&Value>,
) -> Result<String, String> {
    let (dir, folder) = new_folder(parent, base)?;
    let result = (|| -> std::io::Result<()> {
        util::write_new(&dir.join(name), bytes)?;
        util::write_new(
            &dir.join("SHA256SUMS"),
            format!("{sum}  {name}\n").as_bytes(),
        )?;
        let note = if status == "accepted" {
            "CONSENT.md"
        } else {
            "NOTE.md"
        };
        let mut text = consent(c, name, sum, date, user, status);
        if let Some(link) = session {
            // A session run: which session, and the ZIP it came from.
            text.push_str(&format!(
                "\n- Session {}: run {} of {} ({}), from {} (SHA-256 {}); the writer removed {} sample(s) of this run before export.\n",
                link["session"].as_str().unwrap_or(""),
                link["index"],
                link["runs"],
                link["run"].as_str().unwrap_or(""),
                link["source"]["file"].as_str().unwrap_or(""),
                link["source"]["sha256"].as_str().unwrap_or(""),
                link["removed"],
            ));
            util::write_new(&dir.join("SESSION.json"), format!("{link:#}\n").as_bytes())?;
        }
        util::write_new(&dir.join(note), text.as_bytes())
    })();
    match result {
        Ok(()) => Ok(folder),
        Err(e) => {
            // The folder is new and ours: remove the partial copy.
            let _ = fs::remove_dir_all(&dir);
            Err(e.to_string())
        }
    }
}

/// True if Git ignores the path in the checkout.
fn ignored(checkout: &Path, path: &str) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(checkout)
        .args(["check-ignore", "-q", "--no-index", "--", path])
        .status()
        .is_ok_and(|s| s.success())
}

/// A capture corpus fed from accepted ZIPs: its register id, converter
/// format, report key and count field.
struct Corpus {
    dataset: &'static str,
    format: &'static str,
    key: &'static str,
    count: &'static str,
}

const MATH: Corpus = Corpus {
    dataset: MATH_DATASET,
    format: "math-capture",
    key: "math_corpus",
    count: "formulas",
};

const MULTILINE: Corpus = Corpus {
    dataset: MULTILINE_DATASET,
    format: "multiline-capture",
    key: "multiline_corpus",
    count: "samples",
};

/// The steps of `scripts/add-math-capture.sh`: copy the ZIP, named by its
/// hash, to the checkout's ignored `data/raw/` and rebuild the corpus.
pub fn feed_math(ctx: &Context, bytes: &[u8], sum: &str) -> Value {
    feed(ctx, bytes, sum, &MATH)
}

/// The same steps for a multi-line capture, into
/// `inkcommons-volunteer-multiline`. The rebuild fails until the maintainer
/// approves that register entry; the raw copy is kept.
pub fn feed_multiline(ctx: &Context, bytes: &[u8], sum: &str) -> Value {
    feed(ctx, bytes, sum, &MULTILINE)
}

fn feed(ctx: &Context, bytes: &[u8], sum: &str, corpus: &Corpus) -> Value {
    let key = corpus.key;
    let Some(checkout) = &ctx.checkout else {
        return json!({key: "skipped", "reason": "no recognition_checkout configured"});
    };
    let raw_rel = format!("data/raw/{}", corpus.dataset);
    let out_rel = format!("data/generated/{}", corpus.dataset);
    if !checkout.join("crates/corpora").is_dir() {
        return json!({key: "error", "reason": "recognition_checkout is not a recognition checkout"});
    }
    if !ignored(checkout, &format!("{raw_rel}/x.zip"))
        || !ignored(checkout, &format!("{out_rel}/x"))
    {
        return json!({key: "error", "reason": "data/raw or data/generated is not ignored by Git"});
    }
    let raw = checkout.join(&raw_rel);
    if let Err(e) = util::private_dir(&raw) {
        return json!({key: "error", "reason": e.to_string()});
    }
    let present = fs::read_dir(&raw).into_iter().flatten().flatten().any(|e| {
        e.path().extension().is_some_and(|x| x == "zip")
            && fs::read(e.path()).is_ok_and(|b| sha256(&b) == sum)
    });
    let copied = if present {
        "present"
    } else {
        match util::write_new(&raw.join(format!("{}.zip", &sum[..16])), bytes) {
            Ok(()) => "copied",
            Err(e) => return json!({key: "error", "reason": e.to_string()}),
        }
    };
    let mut report = json!({key: "raw", "raw": copied, "rebuilt": false});
    if ctx.rebuild_math {
        report["rebuilt"] = json!(rebuild(checkout, &raw_rel, &out_rel, corpus));
    }
    report
}

/// Rebuild a capture corpus (`inkcommons-volunteer-math` or `-multiline`)
/// from the ZIPs left in its `data/raw/` folder, after an erasure.
pub fn rebuild_corpus(checkout: &Path, dataset: &str) -> Value {
    let corpus = if dataset == MULTILINE_DATASET {
        &MULTILINE
    } else {
        &MATH
    };
    rebuild(
        checkout,
        &format!("data/raw/{}", corpus.dataset),
        &format!("data/generated/{}", corpus.dataset),
        corpus,
    )
}

fn rebuild(checkout: &Path, raw_rel: &str, out_rel: &str, corpus: &Corpus) -> Value {
    let tmp_rel = format!(
        "data/generated/.{}.{}",
        corpus.dataset,
        util::random_hex(4).unwrap_or_default()
    );
    if let Err(e) = util::private_dir(&checkout.join("data/generated")) {
        return json!({"error": e.to_string()});
    }
    let status = Command::new("cargo")
        .current_dir(checkout)
        .args([
            "run",
            "--quiet",
            "--locked",
            "--release",
            "-p",
            "inkcommons-corpora",
            "--",
            "convert",
            "--format",
            corpus.format,
            "--dataset",
            corpus.dataset,
            "--input",
        ])
        .arg(raw_rel)
        .arg("--out")
        .arg(&tmp_rel)
        .status();
    match status {
        Ok(s) if s.success() => {}
        Ok(s) => {
            let _ = fs::remove_dir_all(checkout.join(&tmp_rel));
            return json!({"error": format!("conversion failed ({s})")});
        }
        Err(e) => return json!({"error": format!("cannot run cargo: {e}")}),
    }
    let out = checkout.join(out_rel);
    if out.exists() {
        if let Err(e) = fs::remove_dir_all(&out) {
            return json!({"error": e.to_string()});
        }
    }
    if let Err(e) = fs::rename(checkout.join(&tmp_rel), &out) {
        return json!({"error": e.to_string()});
    }
    let manifest: Value = fs::read_to_string(out.join("manifest.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    json!({corpus.count: manifest[corpus.count], "split": manifest["split"]})
}

/// Rebuild the private index of accepted word samples from the log.
pub fn refresh_words_index(ctx: &Context) -> Result<usize, String> {
    let mut rows = String::new();
    let mut count = 0;
    let mut seen = std::collections::BTreeSet::new();
    let registry = crate::registry::load(&ctx.private_root)?;
    for entry in read_log(ctx) {
        if entry["status"] != "accepted" || entry["kind"] != "words" {
            continue;
        }
        let (Some(folder), Some(name), Some(sum)) = (
            entry["destination"].as_str(),
            entry["file"].as_str(),
            entry["sha256"].as_str(),
        ) else {
            continue;
        };
        if !seen.insert(sum.to_string()) {
            continue;
        }
        let path = ctx.private_root.join(folder).join(name);
        let Ok(bytes) = fs::read(&path) else { continue };
        if sha256(&bytes) != sum {
            return Err(format!("{folder}/{name} changed since it was ingested"));
        }
        let files = zip::read(&bytes, &ctx.limits)?;
        let c = capture::parse(&files)?;
        // Per-sample fields kept as written in the manifest (the page language).
        let manifest: serde_json::Value = files
            .get("manifest.json")
            .and_then(|m| serde_json::from_slice(m).ok())
            .unwrap_or_default();
        // The writer's later correction of the input method, with the original.
        let correction = crate::registry::corrected(
            &registry,
            folder.trim_start_matches("captures/"),
            sum,
            "input",
        );
        let input = correction.map_or(c.input.as_str(), |x| x.value.as_str());
        let recorded = correction.map(|_| c.input.as_str());
        for (i, s) in c.samples.iter().enumerate() {
            let row = json!({
                "zip_sha256": sum, "folder": folder, "zip": name, "sample": s.id,
                "language": c.language, "list": c.list, "set": c.set_name(),
                "evaluation": c.evaluation, "training": c.training, "input": input, "input_recorded": recorded,
                "prompt": s.prompt, "text": s.text, "strokes": s.strokes,
                "reading_errors": s.reading.map(|r| r.0), "reading_cer": s.reading.map(|r| r.1),
                "lang": manifest["samples"][i].get("lang"),
                "startedAt": manifest["samples"][i].get("startedAt"),
                "endedAt": manifest["samples"][i].get("endedAt"),
            });
            rows.push_str(&format!("{row}\n"));
            count += 1;
        }
    }
    util::replace(&ctx.words_index(), rows.as_bytes()).map_err(|e| e.to_string())?;
    Ok(count)
}

/// Recent entries, newest first, and totals of filed ZIPs and samples by
/// kind, use and input method.
pub fn recent(ctx: &Context, limit: usize) -> Value {
    let log = read_log(ctx);
    let mut totals: BTreeMap<&str, BTreeMap<String, u64>> = BTreeMap::new();
    for e in &log {
        if e["status"] != "accepted" {
            continue;
        }
        let samples = e["samples"].as_u64().unwrap_or(0);
        let kind = e["kind"].as_str().unwrap_or("?").to_string();
        let uses = match (
            e["uses"]["evaluation"] == true,
            e["uses"]["training"] == true,
        ) {
            (true, true) => "evaluation+training",
            (true, false) => "evaluation",
            _ => "none",
        };
        let input = e["input"].as_str().unwrap_or("unknown").to_string();
        for (group, key) in [("kind", kind), ("uses", uses.to_string()), ("input", input)] {
            *totals.entry(group).or_default().entry(key).or_default() += samples;
        }
        *totals
            .entry("zips")
            .or_default()
            .entry("accepted".into())
            .or_default() += 1;
    }
    let entries: Vec<Value> = log
        .iter()
        .rev()
        .take(limit)
        .map(|e| {
            json!({
                "at": e["at"].as_str().and_then(crate::dates::parse).map(|u| u.at),
                "status": e["status"], "kind": e["kind"], "file": e["file"],
                "destination": e["destination"], "samples": e["samples"], "uses": e["uses"],
                "input": e["input"], "uploaded_by": e["uploaded_by"], "reasons": e["reasons"],
                "run": e["run"],
            })
        })
        .collect();
    json!({"entries": entries, "samples_accepted": totals})
}
