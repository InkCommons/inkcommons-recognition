//! Raw InkML uploads: one loose `.inkml` file (for example a multi-line text
//! written on the demo), checked strictly and filed untouched in its own
//! capture folder with a generated `manifest.json` (`source: "raw-inkml"`),
//! `CONSENT.md` and `SHA256SUMS`.
//!
//! Also reads folders filed by hand that hold one InkML and a `CONSENT.md`
//! but no manifest: the manifest is then derived in memory from `CONSENT.md`
//! (expected text, formula or text) and nothing is written.
//!
//! The XML is untrusted: no DTD, no entity, no processing instruction, only
//! the X, Y, T and F channels, and limits on size, traces and points.
use crate::capture::{Capture, Kind, Sample, INPUT_METHODS, LICENCE_ID, LICENCE_URL};
use crate::ingest::{self, Context};
use crate::util;
use inkcommons_recognizer::Ink;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Largest accepted InkML file, in bytes.
pub const MAX_BYTES: usize = 4 * 1024 * 1024;
/// Most traces in one file.
pub const MAX_TRACES: usize = 5_000;
/// Most points in one file.
pub const MAX_POINTS: usize = 300_000;
/// Longest expected text, in characters.
pub const MAX_TEXT: usize = 4_000;
/// Largest manifest.json or CONSENT.md read from a raw folder.
const MAX_SIDE_FILE: u64 = 64 * 1024;
const INKML_NS: &str = "http://www.w3.org/2003/InkML";
pub const SOURCE: &str = "raw-inkml";

/// What a strict check of an InkML file found.
pub struct Checked {
    pub ink: Ink,
    /// The embedded `truth` annotation, if any. The demo writes the model's
    /// reading there, so it is only a suggestion for the form.
    pub truth: Option<String>,
    pub language: Option<String>,
    pub traces: usize,
    pub points: usize,
    /// Every point has a time.
    pub timed: bool,
    /// Some point has a pressure above 0.
    pub pressure: bool,
    /// Strokes whose pressure comes from a pen (`capture::pen_pressure`):
    /// values other than 0 and 0.5, which is all a mouse reports.
    pub pen_strokes: usize,
}

impl Checked {
    /// The summary the page shows before filing.
    pub fn summary(&self) -> Value {
        json!({
            "traces": self.traces, "points": self.points, "timed": self.timed,
            "pressure": self.pressure, "truth": self.truth, "language": self.language,
            "lines": self.truth.as_deref().map(line_count),
            "input": self.suggested_input(),
        })
    }

    /// The form's default input method. InkML has no pointer type, so only
    /// the pressure tells: when most strokes have a varying pen pressure, a
    /// pen tablet without screen (the usual desktop case); otherwise the
    /// earlier default, a stylus on the screen. The maintainer can change it.
    pub fn suggested_input(&self) -> &'static str {
        if self.traces > 0 && 2 * self.pen_strokes > self.traces {
            "pen-tablet"
        } else {
            "stylus-screen"
        }
    }
}

fn line_count(text: &str) -> usize {
    text.lines().filter(|l| !l.trim().is_empty()).count().max(1)
}

/// Check an untrusted InkML file.
pub fn check(bytes: &[u8]) -> Result<Checked, String> {
    if bytes.len() > MAX_BYTES {
        return Err(format!("InkML larger than {MAX_BYTES} bytes"));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "InkML is not UTF-8")?;
    let lower = text.to_ascii_lowercase();
    for refused in [
        "<!doctype",
        "<!entity",
        "<!element",
        "<!attlist",
        "<!notation",
    ] {
        if lower.contains(refused) {
            return Err("DTDs and entities are not accepted".into());
        }
    }
    let body = text.trim_start_matches('\u{feff}').trim_start();
    let rest = match body.strip_prefix("<?xml") {
        Some(r) => r.find("?>").map(|i| &r[i + 2..]).ok_or("XML declaration")?,
        None => body,
    };
    if rest.contains("<?") {
        return Err("processing instructions are not accepted".into());
    }
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: 4 * MAX_POINTS as u32,
        ..Default::default()
    };
    let doc =
        roxmltree::Document::parse_with_options(text, options).map_err(|e| format!("XML: {e}"))?;
    let root = doc.root_element();
    if root.tag_name().name() != "ink" || root.tag_name().namespace() != Some(INKML_NS) {
        return Err("not an InkML document".into());
    }
    let mut traces = 0;
    for node in root.descendants().filter(|n| n.is_element()) {
        match node.tag_name().name() {
            "traceFormat" => {
                let names: Vec<&str> = node
                    .children()
                    .filter(|c| c.is_element() && c.tag_name().name() == "channel")
                    .map(|c| c.attribute("name").unwrap_or_default())
                    .collect();
                if names.iter().any(|n| !matches!(*n, "X" | "Y" | "T" | "F")) {
                    return Err("only the X, Y, T and F channels are accepted".into());
                }
                let mut unique = names.clone();
                unique.sort_unstable();
                unique.dedup();
                if unique.len() != names.len() || !names.contains(&"X") || !names.contains(&"Y") {
                    return Err("channels X and Y once each, T and F optional".into());
                }
            }
            "intermittentChannels" => return Err("intermittent channels".into()),
            "trace" => {
                traces += 1;
                if traces > MAX_TRACES {
                    return Err(format!("more than {MAX_TRACES} traces"));
                }
            }
            _ => {}
        }
    }
    let parsed = inkcommons_inkml::read(text).map_err(|e| format!("InkML: {e}"))?;
    let points: usize = parsed.ink.strokes.iter().map(|s| s.points.len()).sum();
    if points == 0 {
        return Err("no ink".into());
    }
    if points > MAX_POINTS {
        return Err(format!("more than {MAX_POINTS} points"));
    }
    let all = || parsed.ink.strokes.iter().flat_map(|s| &s.points);
    let timed = all().all(|p| p.t.is_some());
    let pressure = all().any(|p| p.pressure.is_some_and(|f| f > 0.0));
    let pen_strokes = parsed
        .ink
        .strokes
        .iter()
        .filter(|s| crate::capture::pen_pressure(s))
        .count();
    let truth = parsed
        .annotation("truth")
        .map(|t| t.trim().replace("\r\n", "\n"))
        .filter(|t| !t.is_empty() && t.chars().count() <= MAX_TEXT);
    let language = parsed
        .annotation("language")
        .map(str::trim)
        .filter(|l| (2..=3).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_lowercase()))
        .map(String::from);
    Ok(Checked {
        traces: parsed.ink.strokes.len(),
        ink: parsed.ink,
        truth,
        language,
        points,
        timed,
        pressure,
        pen_strokes,
    })
}

/// What the maintainer says about one file.
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    /// Expected text, lines separated by `\n`.
    pub text: String,
    /// `text`, `number` or `formula` (LaTeX).
    pub kind: String,
    pub multiline: bool,
    pub language: String,
    pub input: String,
    /// The maintainer's own ink: `own_captures` rules.
    pub own: bool,
    pub evaluation: bool,
    pub training: bool,
    pub licence: bool,
}

/// The expected text, cleaned: `\n` line ends, no trailing spaces, no
/// control or format characters.
pub fn clean_text(text: &str) -> Result<String, String> {
    let text = text.replace("\r\n", "\n");
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let text = lines.join("\n").trim().to_string();
    if text.is_empty() {
        return Err("the expected text is empty".into());
    }
    if text.chars().count() > MAX_TEXT {
        return Err(format!(
            "the expected text is longer than {MAX_TEXT} characters"
        ));
    }
    if text.chars().any(|c| {
        (c.is_control() && c != '\n')
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
    }) {
        return Err("the expected text has control characters".into());
    }
    Ok(text)
}

/// Read and check the form fields of an upload.
pub fn form(v: &Value) -> Result<Form, String> {
    let allowed = [
        "text",
        "type",
        "lines",
        "language",
        "input",
        "own",
        "evaluation",
        "training",
        "licence",
    ];
    let o = v.as_object().ok_or("form")?;
    if let Some(k) = o.keys().find(|k| !allowed.contains(&k.as_str())) {
        return Err(format!("unexpected field {k:?}"));
    }
    let text = clean_text(v["text"].as_str().ok_or("expected text")?)?;
    let kind = v["type"].as_str().unwrap_or_default();
    if !matches!(kind, "text" | "number" | "formula") {
        return Err("type must be text, number or formula".into());
    }
    let multiline = match v["lines"].as_str() {
        Some("single") => false,
        Some("multi") => true,
        _ => return Err("lines must be single or multi".into()),
    };
    if !multiline && text.contains('\n') {
        return Err("a single-line text has no line break: choose multi-line".into());
    }
    let language = v["language"].as_str().unwrap_or_default();
    if !matches!(language, "fr" | "en" | "und") {
        return Err("language must be fr, en or und".into());
    }
    let input = v["input"].as_str().unwrap_or_default();
    if !INPUT_METHODS.contains(&input) {
        return Err("unknown input method".into());
    }
    let flag = |k: &str| {
        v.get(k)
            .map_or(Ok(false), |b| b.as_bool().ok_or(k.to_string()))
    };
    let own = flag("own")?;
    let (evaluation, training, licence) = if own {
        // own_captures rules: private evaluation and training, never published.
        (true, true, false)
    } else {
        (flag("evaluation")?, flag("training")?, flag("licence")?)
    };
    if training && !evaluation {
        return Err("training needs evaluation, as for ZIPs".into());
    }
    if !own && !evaluation {
        return Err("no use allowed: nothing to file (tick “my ink” or a use)".into());
    }
    Ok(Form {
        text,
        kind: kind.into(),
        multiline,
        language: language.into(),
        input: input.into(),
        own,
        evaluation,
        training,
        licence,
    })
}

fn sample_id(kind: &str) -> &'static str {
    if kind == "formula" {
        "formula-0001"
    } else {
        "word-0001"
    }
}

/// The generated manifest of a raw upload.
pub fn manifest(f: &Form, file: &str, sum: &str, c: &Checked) -> Value {
    let math = f.kind == "formula";
    let mut sample = json!({
        "id": sample_id(&f.kind), "file": file, "sha256": sum, "prompt": f.text,
        "lines": line_count(&f.text), "strokes": c.traces, "points": c.points,
        "timed": c.timed,
    });
    if !math {
        sample["outputType"] = json!(f.kind);
    }
    let mut m = json!({
        "version": 2,
        "source": SOURCE,
        "kind": if math { "math" } else { "words" },
        "list": "raw",
        "language": if math { "und" } else { f.language.as_str() },
        "device": "unspecified",
        "input": {"method": f.input, "guessed": f.input},
        "lines": if f.multiline { "multi" } else { "single" },
        "own": f.own,
        "contributor": {"version": 1, "credit": "anonymous",
                        "uses": {"evaluation": f.evaluation, "training": f.training}},
        "publishable": f.licence && f.evaluation && !f.own,
        "samples": [sample],
    });
    if f.licence && !f.own {
        m["licence"] = json!({"id": LICENCE_ID, "url": LICENCE_URL, "accepted": true});
    }
    m
}

fn consent(f: &Form, file: &str, sum: &str, date: &str, user: &str) -> String {
    let owner = if f.own {
        "the maintainer's own ink, private: evaluation and training allowed, never published \
         (own_captures rules, recorded as `own` in manifest.json)"
            .to_string()
    } else {
        format!(
            "contributor, anonymous; uses: {}",
            match (f.evaluation, f.training) {
                (true, true) => "evaluation and training",
                _ => "evaluation only",
            }
        )
    };
    [
        format!("# Raw InkML upload, {date}"),
        String::new(),
        format!("- Status: accepted, filed by inkinbox on {date}. Uploaded by: {user}."),
        format!("- File: {file}, SHA-256 {sum}, stored untouched."),
        format!("- Owner: {owner}."),
        format!(
            "- Type {}, {} line(s), language {}, input method {}.",
            f.kind,
            if f.multiline { "several" } else { "one" },
            f.language,
            f.input
        ),
        "- Expected text: in manifest.json only.".into(),
        format!(
            "- Licence: {}. publishable = {}.",
            if f.licence && !f.own {
                LICENCE_ID
            } else {
                "none"
            },
            f.licence && f.evaluation && !f.own
        ),
        String::new(),
    ]
    .join("\n")
}

/// A safe stored name for an uploaded InkML file.
pub fn stored_name(original: &str) -> String {
    let base = original.rsplit(['/', '\\']).next().unwrap_or_default();
    let ok = (7..=100).contains(&base.len())
        && base.ends_with(".inkml")
        && !base.starts_with('.')
        && !base.contains("..")
        && base
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if ok {
        base.to_string()
    } else {
        "ink.inkml".to_string()
    }
}

/// Check and file one raw InkML upload. Returns the intake report, also
/// appended to the intake log.
pub fn file(ctx: &Context, original: &str, bytes: &[u8], f: &Form, user: &str) -> Value {
    let name = stored_name(original);
    let sum = ingest::sha256(bytes);
    let mut report = json!({"file": name, "sha256": sum, "uploaded_by": user, "kind": SOURCE,
                            "reasons": []});
    let reject = |mut report: Value, reason: String| {
        report["status"] = json!("rejected");
        report["reasons"] = json!([reason]);
        ingest::finish(ctx, report)
    };
    if let Err(e) = ctx.prepare() {
        return reject(report, e);
    }
    let checked = match check(bytes) {
        Ok(c) => c,
        Err(e) => return reject(report, e),
    };
    if let Some(folder) = ingest::known(ctx).get(&sum) {
        return reject(
            report,
            format!("duplicate: the same file is already in {folder}"),
        );
    }
    let (date, _) = ctx.today();
    let (dir, folder) = match ingest::new_folder(&ctx.captures(), &format!("{date}-inkml")) {
        Ok(d) => d,
        Err(e) => return reject(report, e),
    };
    let m = manifest(f, &name, &sum, &checked);
    let written = (|| -> std::io::Result<()> {
        util::write_new(&dir.join(&name), bytes)?;
        util::write_new(&dir.join("manifest.json"), pretty(&m).as_bytes())?;
        util::write_new(
            &dir.join("CONSENT.md"),
            consent(f, &name, &sum, &date, user).as_bytes(),
        )?;
        util::write_new(
            &dir.join("SHA256SUMS"),
            format!("{sum}  {name}\n").as_bytes(),
        )
    })();
    if let Err(e) = written {
        let _ = fs::remove_dir_all(&dir);
        return reject(report, format!("could not file the InkML: {e}"));
    }
    report["status"] = json!("accepted");
    report["destination"] = json!(format!("captures/{folder}"));
    report["id"] = json!(folder);
    report["samples"] = json!(1);
    report["uses"] = json!({"evaluation": f.evaluation, "training": f.training});
    report["input"] = json!(f.input);
    report["own"] = json!(f.own);
    ingest::finish(ctx, report)
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default() + "\n"
}

fn is_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

fn read_small(path: &Path) -> Result<String, String> {
    let bytes = ingest::read_limited(path, MAX_SIDE_FILE)?;
    String::from_utf8(bytes).map_err(|_| "not UTF-8".into())
}

/// The InkML file of a raw folder: named in the generated manifest, or the
/// only `.inkml` of a folder filed by hand with a `CONSENT.md` and no
/// manifest (`derived`).
pub fn detect(dir: &Path, names: &[String]) -> Option<(String, bool)> {
    let plain = |n: &str| {
        (7..=100).contains(&n.len())
            && n.ends_with(".inkml")
            && !n.starts_with('.')
            && !n.contains("..")
            && n.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    };
    if is_file(&dir.join("manifest.json")) {
        let m: Value = serde_json::from_str(&read_small(&dir.join("manifest.json")).ok()?).ok()?;
        if m["source"] != SOURCE {
            return None;
        }
        let file = m["samples"][0]["file"].as_str()?;
        return (plain(file) && is_file(&dir.join(file))).then(|| (file.to_string(), false));
    }
    let inkml: Vec<&String> = names
        .iter()
        .filter(|n| n.ends_with(".inkml") && is_file(&dir.join(n.as_str())))
        .collect();
    (inkml.len() == 1 && plain(inkml[0]) && is_file(&dir.join("CONSENT.md")))
        .then(|| (inkml[0].clone(), true))
}

/// The expected text written in a hand-filed `CONSENT.md`: after a label
/// such as "Vérité terrain", "Texte attendu", "Expected text" or "Truth",
/// either on the same line after the colon, or on the following lines up
/// to a blank line or the next "Label : value" line.
pub fn consent_truth(text: &str) -> Option<String> {
    const LABELS: [&str; 5] = [
        "vérité terrain",
        "texte attendu",
        "expected text",
        "ground truth",
        "truth",
    ];
    let lines: Vec<&str> = text.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        let lower = line
            .trim()
            .trim_start_matches(['-', '*', ' '])
            .to_lowercase();
        if !LABELS.iter().any(|l| lower.starts_with(l)) {
            continue;
        }
        let Some((_, after)) = line.split_once(':') else {
            continue;
        };
        let after = after.trim().trim_matches('`');
        if !after.is_empty() {
            return clean_text(after).ok();
        }
        let mut out = Vec::new();
        for next in &lines[i + 1..] {
            let t = next.trim();
            if t.is_empty() || t.contains(" : ") || t.ends_with(" :") || t.starts_with('#') {
                break;
            }
            out.push(t);
        }
        return clean_text(&out.join("\n")).ok();
    }
    None
}

/// A manifest derived from a hand-filed folder (one InkML and CONSENT.md):
/// in memory only. Uses are none unless the folder is in `own_captures`.
fn derived(consent: &str, file: &str, sum: &str, c: &Checked, own: bool) -> Value {
    let head: String = consent.lines().take(3).collect::<Vec<_>>().join(" ");
    let head = head.to_lowercase();
    let math = head.contains("formul") || head.contains("latex");
    let truth = consent_truth(consent);
    let text = truth.clone().unwrap_or_default();
    let f = Form {
        text: text.clone(),
        kind: if math { "formula" } else { "text" }.into(),
        multiline: text.contains('\n'),
        language: c.language.clone().unwrap_or_else(|| "und".into()),
        input: "unknown".into(),
        own,
        evaluation: own,
        training: own,
        licence: false,
    };
    let mut m = manifest(&f, file, sum, c);
    m["derived"] = json!("CONSENT.md");
    m["input"] = json!(null);
    m["samples"][0]["confirmed"] = json!(truth.is_some());
    if !matches!(f.language.as_str(), "fr" | "en") && !math {
        m["language"] = json!("und");
    }
    m
}

/// A raw capture read from its folder.
pub struct Parts {
    pub files: BTreeMap<String, Vec<u8>>,
    pub capture: Capture,
    pub manifest: Value,
    pub sha256: String,
    pub verified: bool,
    pub own: bool,
}

fn listed(dir: &Path, file: &str) -> Option<String> {
    fs::read_to_string(dir.join("SHA256SUMS"))
        .ok()?
        .lines()
        .find_map(|l| {
            let (sum, name) = l.split_once("  ")?;
            (name == file).then(|| sum.to_string())
        })
}

/// Read and check a raw capture. `own` is true when the folder is listed in
/// `own_captures`; a generated manifest may also say `own`.
pub fn load(dir: &Path, file: &str, derived_manifest: bool, own: bool) -> Result<Parts, String> {
    let bytes = ingest::read_limited(&dir.join(file), MAX_BYTES as u64)?;
    let sum = ingest::sha256(&bytes);
    let recorded = listed(dir, file);
    if recorded.as_ref().is_some_and(|r| *r != sum) {
        return Err("the InkML changed since it was filed (SHA-256 mismatch)".into());
    }
    let checked = check(&bytes)?;
    let manifest = if derived_manifest {
        derived(
            &read_small(&dir.join("CONSENT.md"))?,
            file,
            &sum,
            &checked,
            own,
        )
    } else {
        let m: Value = serde_json::from_str(&read_small(&dir.join("manifest.json"))?)
            .map_err(|e| format!("manifest.json: {e}"))?;
        validate(&m, file, &sum)?;
        m
    };
    let own = own || manifest["own"] == true;
    let s = &manifest["samples"][0];
    let kind = if manifest["kind"] == "math" {
        Kind::Math
    } else {
        Kind::Words
    };
    let prompt = s["prompt"].as_str().unwrap_or_default().to_string();
    // Until line segmentation lands, a multi-line text is read and scored as
    // one line: its lines joined by spaces.
    let text = prompt.lines().map(str::trim).collect::<Vec<_>>().join(" ");
    let id = s["id"].as_str().unwrap_or("word-0001").to_string();
    let pressures: Vec<f32> = checked
        .ink
        .strokes
        .iter()
        .flat_map(|s| &s.points)
        .filter_map(|p| p.pressure)
        .filter(|f| *f > 0.0)
        .collect();
    let uses = &manifest["contributor"]["uses"];
    let capture = Capture {
        kind,
        manifest_version: 2,
        list: "raw".into(),
        language: manifest["language"].as_str().unwrap_or("und").into(),
        device: "unspecified".into(),
        input: manifest["input"]["method"]
            .as_str()
            .unwrap_or("unknown")
            .into(),
        guessed: None,
        credit: "anonymous".into(),
        name: None,
        evaluation: own || uses["evaluation"] == true,
        training: own || uses["training"] == true,
        licence: manifest["licence"]["accepted"] == true,
        publishable: manifest["publishable"] == true && !own,
        samples: vec![Sample {
            id: id.clone(),
            prompt,
            confirmed: !text.is_empty() && s["confirmed"] != false,
            text,
            strokes: checked.traces,
            reading: None,
            split: None,
        }],
        run: None,
        pressure: (!pressures.is_empty()).then(|| {
            (
                pressures.iter().cloned().fold(f32::MAX, f32::min),
                pressures.iter().cloned().fold(f32::MIN, f32::max),
            )
        }),
        // A raw InkML has no pointer type.
        pen_as_mouse: 0,
        split: None,
        // A raw InkML file has no writer profile.
        writer: None,
    };
    let mut files = BTreeMap::new();
    files.insert(format!("{id}.inkml"), bytes);
    Ok(Parts {
        files,
        capture,
        manifest,
        sha256: sum,
        verified: recorded.is_some(),
        own,
    })
}

/// Check a generated manifest against the schema `manifest` writes.
fn validate(m: &Value, file: &str, sum: &str) -> Result<(), String> {
    let keys = |v: &Value, allowed: &[&str]| {
        v.as_object()
            .is_some_and(|o| o.keys().all(|k| allowed.contains(&k.as_str())))
    };
    let s = &m["samples"][0];
    let ok = keys(
        m,
        &[
            "version",
            "source",
            "kind",
            "list",
            "language",
            "device",
            "input",
            "lines",
            "own",
            "contributor",
            "licence",
            "publishable",
            "samples",
        ],
    ) && m["version"] == 2
        && m["source"] == SOURCE
        && matches!(m["kind"].as_str(), Some("words" | "math"))
        && matches!(m["language"].as_str(), Some("fr" | "en" | "und"))
        && matches!(m["lines"].as_str(), Some("single" | "multi"))
        && m["own"].is_boolean()
        && m["publishable"].is_boolean()
        && m["input"]["method"]
            .as_str()
            .is_some_and(|i| INPUT_METHODS.contains(&i))
        && m["contributor"]["uses"]["evaluation"].is_boolean()
        && m["contributor"]["uses"]["training"].is_boolean()
        && (m["contributor"]["uses"]["evaluation"] == true
            || m["contributor"]["uses"]["training"] == false)
        && m["samples"].as_array().is_some_and(|a| a.len() == 1)
        && keys(
            s,
            &[
                "id",
                "file",
                "sha256",
                "prompt",
                "lines",
                "strokes",
                "points",
                "timed",
                "outputType",
            ],
        )
        && s["id"]
            == sample_id(if m["kind"] == "math" {
                "formula"
            } else {
                "text"
            })
        && s["file"] == file
        && s["prompt"]
            .as_str()
            .is_some_and(|p| clean_text(p).ok().as_deref() == Some(p))
        && (m["kind"] == "math" || matches!(s["outputType"].as_str(), Some("text" | "number")));
    if !ok {
        return Err("invalid raw-inkml manifest".into());
    }
    if s["sha256"] != sum {
        return Err("the InkML does not match its manifest (SHA-256)".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consent_truth_reads_labelled_text() {
        let multi = "Intro line, 2026-01-01.\nVérité terrain (relue) :\nabc def\nghi\nLecture du site (x) : zzz\nUsage : private.\n";
        assert_eq!(consent_truth(multi).as_deref(), Some("abc def\nghi"));
        let inline = "Formula written on the demo.\nVérité terrain : `x^{2}`\nUsage : private.\n";
        assert_eq!(consent_truth(inline).as_deref(), Some("x^{2}"));
        assert_eq!(consent_truth("Nothing here.\n"), None);
    }

    #[test]
    fn form_rules() {
        let base = json!({"text": "ab\ncd", "type": "text", "lines": "multi", "language": "fr",
                          "input": "stylus-screen", "own": true});
        let f = form(&base).unwrap();
        assert!(f.own && f.evaluation && f.training && !f.licence);
        let mut single = base.clone();
        single["lines"] = json!("single");
        assert!(form(&single).is_err());
        let mut nobody = base.clone();
        nobody["own"] = json!(false);
        assert!(form(&nobody).unwrap_err().contains("no use"));
        nobody["training"] = json!(true);
        assert!(form(&nobody)
            .unwrap_err()
            .contains("training needs evaluation"));
        let mut extra = base.clone();
        extra["path"] = json!("/etc");
        assert!(form(&extra).is_err());
        let mut ctl = base;
        ctl["text"] = json!("a\u{202e}b");
        assert!(form(&ctl).is_err());
    }

    /// A synthetic InkML with the given pressures, one trace per list.
    fn pressured(traces: &[&[&str]]) -> String {
        let traces: Vec<String> = traces
            .iter()
            .map(|ps| {
                let points: Vec<String> = ps
                    .iter()
                    .enumerate()
                    .map(|(i, p)| format!("{} {} {p}", i * 3, i * 2))
                    .collect();
                format!("<trace>{}</trace>", points.join(", "))
            })
            .collect();
        format!(
            "<ink xmlns=\"http://www.w3.org/2003/InkML\"><traceFormat><channel name=\"X\"/>\
             <channel name=\"Y\"/><channel name=\"F\"/></traceFormat>{}</ink>",
            traces.concat()
        )
    }

    #[test]
    fn the_input_method_default_follows_the_pressure() {
        let tablet = pressured(&[&["0.0001", "0.31", "0.67", "0"], &["0.2", "0.4", "0"]]);
        let c = check(tablet.as_bytes()).unwrap();
        assert_eq!(c.pen_strokes, 2);
        assert_eq!(c.suggested_input(), "pen-tablet");
        assert_eq!(c.summary()["input"], "pen-tablet");
        // A mouse: 0.5 while pressed, 0 at release.
        let mouse = pressured(&[&["0.5", "0.5", "0"], &["0.5", "0"]]);
        assert_eq!(
            check(mouse.as_bytes()).unwrap().suggested_input(),
            "stylus-screen"
        );
        // Mostly mouse-like strokes: the earlier default stays.
        let mixed = pressured(&[&["0.5", "0"], &["0.5", "0"], &["0.3", "0.6"]]);
        assert_eq!(
            check(mixed.as_bytes()).unwrap().suggested_input(),
            "stylus-screen"
        );
        let flat = "<ink xmlns=\"http://www.w3.org/2003/InkML\"><trace>1 2, 3 4</trace></ink>";
        assert_eq!(
            check(flat.as_bytes()).unwrap().suggested_input(),
            "stylus-screen"
        );
    }

    #[test]
    fn stored_names_are_plain() {
        assert_eq!(stored_name("a/b/demo-1.inkml"), "demo-1.inkml");
        assert_eq!(stored_name("../x.inkml"), "x.inkml");
        assert_eq!(stored_name("bad name.inkml"), "ink.inkml");
        assert_eq!(stored_name("x.xml"), "ink.inkml");
    }
}
