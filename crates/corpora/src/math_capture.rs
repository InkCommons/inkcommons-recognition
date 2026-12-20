//! Maths capture exports of the website (M8.14): ZIPs, or their extracted
//! directories, of formulas written from the prompt list. Only samples that
//! are publishable (CC BY 4.0 accepted and evaluation ticked) and confirmed
//! by the writer are converted, list 1 and 3 sessions to test, list 2 sessions
//! to valid (the dev split), list 4 samples by their prompt's split (dev
//! prompts to valid, test prompts to test) and sessions of the Evaluate page's list
//! (`math-eval-v1`) to `eval-extra`, a split never used for model selection or
//! testing. References are layout-only label graphs of
//! the canonical LaTeX: the writer confirms the formula, not which strokes
//! belong to which symbol. See docs/data/math-capture.md.
use crate::{hash, Inputs, Result};
use inkcommons_eval::{capture_times, decimals, math_prompts, math_reading, session_capture};
use inkcommons_math::{lg, LabelGraph};
use inkcommons_recognizer::math::{MathAnnotation, MathRegion};
use inkcommons_recognizer::Ink;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// How the writer wrote, chosen on the capture page (M1.5). Captures written
/// before it convert with the method "unknown".
pub const INPUT_METHODS: [&str; 6] = [
    "finger",
    "stylus-screen",
    "pen-tablet",
    "mouse",
    "trackpad",
    "other",
];
pub const LICENCE_ID: &str = "CC-BY-4.0";
pub const LICENCE_URL: &str = "https://creativecommons.org/licenses/by/4.0/legalcode.en";
const MAX_ZIP: usize = 64 * 1024 * 1024;

/// Notice for the converted set.
pub const NOTICE: &str = "\
Handwritten formulas contributed by InkCommons volunteers under the Creative
Commons Attribution 4.0 International licence (CC BY 4.0):
https://creativecommons.org/licenses/by/4.0/legalcode.en
Credit: InkCommons volunteers, and the credit names in the consent register.
Changes: converted from capture ZIPs to InkML with layout-only label graphs.
The prompt list (data/prompts/math-v1.toml) is part of InkCommons Recognition
under the MIT licence.
Handwriting is personal data. Keep this set private until the maintainer
approves its publication.
";

fn check(valid: bool, what: &str) -> Result<()> {
    if valid {
        Ok(())
    } else {
        Err(format!("invalid maths capture: {what}").into())
    }
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0xedb8_8320 } else { 0 };
        }
    }
    !crc
}

fn allowed(name: &str) -> bool {
    let numbered = |prefix: &str| {
        name.strip_prefix(prefix)
            .and_then(|s| s.strip_suffix(".inkml"))
            .is_some_and(|n| (4..=5).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
    };
    // Maths formulas and multi-line samples; each kind checks its own names.
    matches!(name, "manifest.json" | "refs.tsv") || numbered("formula-") || numbered("lines-")
}

/// A file of a session run (`run-NN/<name>`, docs/data/session-capture.md):
/// any capture's file names, since a session may hold words and held-out
/// line runs these converters skip.
fn allowed_in_run(name: &str) -> bool {
    let Some((dir, file)) = name.split_once('/') else {
        return false;
    };
    let run = dir
        .strip_prefix("run-")
        .is_some_and(|n| n.len() == 2 && n.bytes().all(|b| b.is_ascii_digit()));
    let numbered = file
        .strip_suffix(".inkml")
        .and_then(|f| f.split_once('-'))
        .is_some_and(|(p, n)| {
            matches!(p, "word" | "formula" | "lines" | "line")
                && (4..=5).contains(&n.len())
                && n.bytes().all(|b| b.is_ascii_digit())
        });
    run && (matches!(file, "manifest.json" | "refs.tsv") || numbered)
}

/// A check shared by the maths and multi-line captures.
fn check_capture(valid: bool, what: &str) -> Result<()> {
    if valid {
        Ok(())
    } else {
        Err(format!("invalid capture: {what}").into())
    }
}

/// What the contributor allowed, checked and recomputed.
pub(crate) struct Consent {
    pub training: bool,
    pub publishable: bool,
}

/// The fields every capture kind shares: units, contributor, credit and
/// licence. `publishable` is recomputed, never trusted.
pub(crate) fn consent(m: &Value) -> Result<Consent> {
    check_capture(
        m["units"]
            == json!({"X": "CSS px", "Y": "CSS px", "T": "ms from first point of sample",
                      "F": "PointerEvent.pressure"}),
        "units",
    )?;
    let uses = &m["contributor"]["uses"];
    let (evaluation, training) = (uses["evaluation"].as_bool(), uses["training"].as_bool());
    let (Some(evaluation), Some(training)) = (evaluation, training) else {
        return Err("invalid capture: contributor uses".into());
    };
    check_capture(
        m["contributor"]["version"] == 1 && (evaluation || !training),
        "contributor",
    )?;
    check_capture(
        matches!(
            m["contributor"]["credit"].as_str(),
            Some("anonymous" | "named")
        ),
        "credit",
    )?;
    let licence = &m["licence"];
    check_capture(
        licence["id"] == LICENCE_ID && licence["url"] == LICENCE_URL,
        "licence",
    )?;
    let accepted = licence["accepted"]
        .as_bool()
        .ok_or("invalid capture: licence")?;
    // Recompute: never trust the flag alone.
    let publishable = accepted && evaluation;
    check_capture(m["publishable"] == publishable, "publishable flag")?;
    Ok(Consent {
        training,
        publishable,
    })
}

/// Read the store-only ZIP dialect of the capture page: no compression, no
/// directories, no data descriptors, known file names only. The local
/// headers are walked in order and must end at the central directory.
pub fn unzip(bytes: &[u8]) -> Result<BTreeMap<String, String>> {
    check_capture(bytes.len() <= MAX_ZIP && bytes.len() >= 22, "ZIP size")?;
    let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
    let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let end = bytes.len() - 22;
    check_capture(u32_at(end) == 0x0605_4b50, "end of central directory")?;
    let count = u16_at(end + 10);
    let start = u32_at(end + 16) as usize;
    check_capture(count >= 3 && start <= end, "directory")?;
    let mut files = BTreeMap::new();
    let mut offset = 0;
    for _ in 0..count {
        check_capture(
            offset + 30 <= start && u32_at(offset) == 0x0403_4b50,
            "local header",
        )?;
        check_capture(
            u16_at(offset + 6) & 0x08 == 0 && u16_at(offset + 8) == 0,
            "stored entry",
        )?;
        let size = u32_at(offset + 18) as usize;
        check_capture(size == u32_at(offset + 22) as usize, "stored size")?;
        let (name_len, extra) = (u16_at(offset + 26), u16_at(offset + 28));
        let at = offset + 30 + name_len + extra;
        check_capture(at + size <= start, "entry length")?;
        let name = std::str::from_utf8(&bytes[offset + 30..offset + 30 + name_len])?;
        check_capture(allowed(name) || allowed_in_run(name), "file name")?;
        let data = &bytes[at..at + size];
        check_capture(crc32(data) == u32_at(offset + 14), "CRC")?;
        let text = String::from_utf8(data.to_vec())?;
        check_capture(
            files.insert(name.to_string(), text).is_none(),
            "duplicate file",
        )?;
        offset = at + size;
    }
    check_capture(offset == start, "directory offset")?;
    Ok(files)
}

/// One written formula, ready for output.
struct Formula {
    split: &'static str,
    session: String,
    sample: String,
    prompt: String,
    latex: String,
    ink: Ink,
    training: bool,
    input: &'static str,
    /// The pad's guide geometry, in ink coordinates, when the page recorded it.
    guides: Option<Value>,
    /// What the Evaluate page's maths model read, when the page recorded it.
    reading: Option<Value>,
    /// The page language the formula was shown in (`fr` or `en`), when recorded.
    lang: Option<String>,
    /// Whether the writer opened the handwritten model, when recorded.
    model_shown: Option<bool>,
    /// When it was written (`startedAt`, `endedAt`, UTC), when recorded.
    times: Option<(String, String)>,
}

#[derive(Default)]
struct Counts {
    sessions: usize,
    unpublishable_sessions: usize,
    unpublishable: usize,
    unconfirmed: usize,
    duplicate_sessions: usize,
    duplicate_formulas: usize,
}

fn session(files: &BTreeMap<String, String>, counts: &mut Counts) -> Result<Vec<Formula>> {
    let text = files.get("manifest.json").ok_or("manifest.json missing")?;
    let key = hash(text)[..16].to_string();
    let m: Value = serde_json::from_str(text)?;
    let keys = [
        "version",
        "kind",
        "prompts",
        "language",
        "device",
        "input",
        "units",
        "contributor",
        "licence",
        "publishable",
        "writer",
        "confirmation",
        "samples",
    ];
    let object = m.as_object().ok_or("manifest is not an object")?;
    check(
        object.keys().all(|k| keys.contains(&k.as_str())),
        "manifest fields",
    )?;
    // The optional writer profile (ADR 0042) is checked, never copied into
    // the corpus.
    inkcommons_eval::writer_profile::of_manifest(object)?;
    check(
        m["version"] == 1 && m["kind"] == "math" && m["language"] == "und",
        "manifest version",
    )?;
    check(m["confirmation"] == "formula", "confirmation")?;
    // The prompt list decides the split: lists 1 and 3 are test, list 2 dev
    // (valid), the Evaluate page's list eval-extra; list 4 per prompt.
    let version = m["prompts"]["version"].as_u64().unwrap_or(0) as u32;
    let list_id = m["prompts"]["list"].as_str().unwrap_or_default();
    let split = math_prompts::split_in(list_id, version);
    check(split.is_some(), "prompt list")?;
    let Consent {
        training,
        publishable,
    } = consent(&m)?;
    let input = input_method(&m)?;
    let samples = m["samples"]
        .as_array()
        .ok_or("invalid maths capture: samples")?;
    let refs = files.get("refs.tsv").ok_or("refs.tsv missing")?;
    let refs: Vec<&str> = refs.lines().collect();
    check(
        refs.len() == samples.len() && files.len() == samples.len() + 2,
        "file count",
    )?;
    counts.sessions += 1;
    if !publishable {
        counts.unpublishable_sessions += 1;
        counts.unpublishable += samples.len();
        return Ok(Vec::new());
    }
    let list = math_prompts::list_in(list_id, version).expect("checked");
    let mut out = Vec::new();
    for (i, s) in samples.iter().enumerate() {
        let id = format!("formula-{:04}", i + 1);
        let file = format!("{id}.inkml");
        check(
            s["id"] == id.as_str() && s["file"] == file.as_str(),
            "sample id",
        )?;
        let prompt = s["prompt"]
            .as_str()
            .ok_or("invalid maths capture: prompt")?;
        let latex = s["latex"].as_str().ok_or("invalid maths capture: latex")?;
        let expected = list
            .get(prompt)
            .ok_or_else(|| format!("{id}: prompt {prompt} is not in the current list"))?;
        // The prompt form or its French display form, as `lang` requires;
        // kept exactly as written.
        let lang = decimals::lang(s).map_err(|e| format!("invalid maths capture: {id}: {e}"))?;
        let model_shown =
            decimals::model_shown(s).map_err(|e| format!("invalid maths capture: {id}: {e}"))?;
        let times =
            capture_times::sample(s).map_err(|e| format!("invalid maths capture: {id}: {e}"))?;
        decimals::check_math_latex(latex, &expected.canonical, lang)
            .map_err(|e| format!("invalid maths capture: {id}: {e}"))?;
        check(refs[i] == format!("{id}\t{prompt}\t{latex}"), "references")?;
        let reading = reading(s, latex)?;
        if s["confirmed"] != true {
            counts.unconfirmed += 1;
            continue;
        }
        let xml = files.get(&file).ok_or("sample file missing")?;
        let doc = inkcommons_inkml::read(xml)?;
        check(doc.annotation("truth") == Some(latex), "InkML truth")?;
        check(doc.annotation("prompt") == Some(prompt), "InkML prompt")?;
        check(
            doc.annotation("source") == Some("inkcommons-math-capture"),
            "InkML source",
        )?;
        let pointers = s["pointerTypes"]
            .as_array()
            .ok_or("invalid maths capture: pointers")?;
        check(
            !doc.ink.strokes.is_empty()
                && pointers.len() == doc.ink.strokes.len()
                && doc.ink.strokes.iter().all(|t| !t.points.is_empty()),
            "strokes",
        )?;
        pressure_matches(s, &doc.ink)?;
        capture_times::inkml(xml, times.as_ref().map(|t| t.0.as_str()))
            .map_err(|e| format!("invalid maths capture: {file}: {e}"))?;
        let guides = guides(s)?;
        out.push(Formula {
            // The prompt's split: the list's for lists 1 to 3 and the
            // Evaluate list, the prompt's own for list 4.
            split: expected.split,
            session: key.clone(),
            sample: id,
            prompt: prompt.into(),
            latex: latex.into(),
            ink: doc.ink,
            training,
            input,
            guides,
            reading,
            lang: lang.map(Into::into),
            model_shown,
            times,
        });
    }
    Ok(out)
}

/// A short free text from the page: 1 to 64 characters, no control or
/// format characters, no leading, trailing or double spaces.
fn short_text(text: &str) -> bool {
    let count = text.chars().count();
    (1..=64).contains(&count)
        && text.trim() == text
        && !text.contains("  ")
        && !text.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{feff}')
        })
}

/// The optional `pressure` of a sample, `{ "min", "max" }` of its F channel
/// while writing (lift points, with pressure 0, left out: `Ink::pressure_range`),
/// must match the ink. Equal values flag a device that reported no pressure,
/// such as a pen reaching the browser as a mouse. Older captures have none.
pub(crate) fn pressure_matches(sample: &Value, ink: &Ink) -> Result<()> {
    let Some(range) = sample.get("pressure") else {
        return Ok(());
    };
    let (min, max) = ink
        .pressure_range()
        .map_or((f64::NAN, f64::NAN), |(lo, hi)| (lo as f64, hi as f64));
    // Captures written before lift points were left out kept every point.
    let (old_min, old_max) = ink
        .strokes
        .iter()
        .flat_map(|s| &s.points)
        .filter_map(|p| p.pressure)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), f| {
            (lo.min(f as f64), hi.max(f as f64))
        });
    let close = |key: &str, value: f64| {
        range[key]
            .as_f64()
            .is_some_and(|v| (v - value).abs() < 1e-6)
    };
    check_capture(
        range.as_object().is_some_and(|o| o.len() == 2)
            && ((close("min", min) && close("max", max))
                || (close("min", old_min) && close("max", old_max))),
        "pressure",
    )
}

/// The optional `reading` of a sample: the Evaluate page's maths model
/// reading, checked against the formula's tokens (`math_reading::check`).
/// Older captures and capture-page sessions have none.
fn reading(sample: &Value, latex: &str) -> Result<Option<Value>> {
    let Some(reading) = sample.get("reading") else {
        return Ok(None);
    };
    math_reading::check(reading, latex).map_err(|e| format!("invalid maths capture: {e}"))?;
    Ok(Some(reading.clone()))
}

/// The optional `guides` of a sample: the pad's x-height, line height and
/// baseline Y in ink coordinates (CSS px), as the page drew them when the
/// formula was written, and optionally the paper shown behind the pad:
/// `paper`, `paperSize` (only with a paper other than `none`) and `margin`
/// (only with `seyes`). Older captures have none. Kept for normalisation and
/// analysis; the ink itself is never rescaled.
pub(crate) fn guides(sample: &Value) -> Result<Option<Value>> {
    let Some(guides) = sample.get("guides") else {
        return Ok(None);
    };
    let number = |key: &str, lo: f64, hi: f64| {
        guides[key]
            .as_f64()
            .filter(|v| v.is_finite() && (lo..=hi).contains(v))
    };
    let (x_height, line_height) = (
        number("xHeight", 1e-3, 1e4),
        number("lineHeight", 1e-3, 1e4),
    );
    let paper = guides.get("paper");
    let ruled = paper.is_some_and(|p| p != "none");
    let paper_ok = paper.is_none_or(|p| {
        ["none", "baseline", "lines", "grid", "seyes"]
            .iter()
            .any(|k| p == *k)
    });
    let size_ok =
        guides.get("paperSize").is_none() || (ruled && number("paperSize", 1e-3, 1e4).is_some());
    let margin_ok = guides.get("margin").is_none()
        || (paper.is_some_and(|p| p == "seyes")
            && guides["margin"].as_u64().is_some_and(|m| m <= 3));
    // A catalogue ruling (inkcommons-core) shown behind the pad: a known id,
    // with `paper` set to the closest of the five papers, never `none`.
    let ruling_ok = guides.get("ruling").is_none()
        || (ruled && inkcommons_eval::rulings::known(&guides["ruling"]));
    check_capture(
        guides.as_object().is_some_and(|o| {
            o.keys().all(|k| {
                matches!(
                    k.as_str(),
                    "xHeight"
                        | "lineHeight"
                        | "baselineY"
                        | "unit"
                        | "paper"
                        | "paperSize"
                        | "margin"
                        | "ruling"
                )
            })
        }) && guides["unit"] == "CSS px"
            && x_height.zip(line_height).is_some_and(|(x, l)| x <= l)
            && number("baselineY", -1e6, 1e6).is_some()
            && paper_ok
            && size_ok
            && margin_ok
            && ruling_ok,
        "guides",
    )?;
    Ok(Some(guides.clone()))
}

/// The writer's input method, or "unknown" for captures written before it.
/// `detail` goes with "other" only and is not carried into the corpus.
pub(crate) fn input_method(m: &Value) -> Result<&'static str> {
    let Some(input) = m.get("input") else {
        return Ok("unknown");
    };
    let object = input.as_object().ok_or("invalid capture: input")?;
    let known = |v: &Value| INPUT_METHODS.iter().find(|&&k| v == k).copied();
    let method = known(&input["method"]);
    check_capture(
        object
            .keys()
            .all(|k| matches!(k.as_str(), "method" | "detail" | "guessed"))
            && method.is_some()
            && known(&input["guessed"]).is_some()
            && (method == Some("other")) == object.contains_key("detail")
            && object
                .get("detail")
                .is_none_or(|d| d.as_str().is_some_and(short_text)),
        "input",
    )?;
    Ok(method.expect("checked"))
}

/// Every session of the input: `*.zip` files and directories with a
/// `manifest.json`.
/// The runs of `kind` of a session (docs/data/session-capture.md), each as a
/// single-run capture completed with the session's shared keys.
fn runs_of(files: BTreeMap<String, String>, kind: &str) -> Result<Vec<BTreeMap<String, String>>> {
    let bytes = files
        .into_iter()
        .map(|(n, t)| (n, t.into_bytes()))
        .collect();
    let session = session_capture::expand(&bytes)?;
    let mut out = Vec::new();
    for run in session.runs.into_iter().filter(|r| r.kind == kind) {
        let mut files = BTreeMap::new();
        for (name, data) in run.files {
            check_capture(allowed(&name), "file name")?;
            files.insert(name, String::from_utf8(data)?);
        }
        out.push(files);
    }
    Ok(out)
}

/// The captures of `kind` (`math` or `multiline`) in the input: single-run
/// ZIPs and extracted directories, and the runs of that kind of session ZIPs
/// or extracted session directories (docs/data/session-capture.md), each
/// completed with the session's shared keys and checked like a single-run
/// capture. Other runs are skipped.
pub(crate) fn sessions(inputs: &mut Inputs, kind: &str) -> Result<Vec<BTreeMap<String, String>>> {
    let mut out = Vec::new();
    for zip in inputs.paths("zip") {
        let files = unzip(&inputs.read_bytes(&zip)?)?;
        let manifest: Value =
            serde_json::from_str(files.get("manifest.json").ok_or("manifest.json missing")?)?;
        if session_capture::is_session(&manifest) {
            out.extend(runs_of(files, kind)?);
        } else {
            check_capture(files.keys().all(|n| allowed(n)), "file name")?;
            out.push(files);
        }
    }
    let manifests: Vec<PathBuf> = inputs
        .paths("json")
        .into_iter()
        .filter(|p| p.file_name().and_then(|n| n.to_str()) == Some("manifest.json"))
        .collect();
    // Extracted session directories: their runs are read with the session.
    let mut session_dirs = BTreeSet::new();
    for manifest in &manifests {
        if session_capture::is_session(&serde_json::from_str(&inputs.read(manifest)?)?) {
            session_dirs.insert(manifest.parent().map(Path::to_path_buf).unwrap_or_default());
        }
    }
    for manifest in manifests {
        let dir = manifest.parent().map(Path::to_path_buf).unwrap_or_default();
        if dir.parent().is_some_and(|p| session_dirs.contains(p))
            && dir
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("run-"))
        {
            continue;
        }
        let session = session_dirs.contains(&dir);
        let mut files = BTreeMap::new();
        let names: Vec<PathBuf> = inputs
            .paths("inkml")
            .into_iter()
            .chain(inputs.paths("tsv"))
            .chain(inputs.paths("json"))
            .filter(|p| {
                p.parent() == Some(dir.as_path())
                    || (session && p.parent().and_then(Path::parent) == Some(dir.as_path()))
            })
            .collect();
        for path in names {
            let name = path
                .strip_prefix(&dir)
                .ok()
                .and_then(|n| n.to_str())
                .ok_or("file name")?
                .replace(std::path::MAIN_SEPARATOR, "/");
            if !session && path.extension().is_some_and(|e| e == "json") && name != "manifest.json"
            {
                continue;
            }
            check_capture(
                if session {
                    name == "manifest.json" || allowed_in_run(&name)
                } else {
                    allowed(&name)
                },
                "file name",
            )?;
            files.insert(name, inputs.read(&path)?);
        }
        if session {
            out.extend(runs_of(files, kind)?);
        } else {
            out.push(files);
        }
    }
    Ok(out)
}

/// Only exact re-exports of the whole run qualify. Compare file names and
/// contents, including refs.tsv. The ZIP container and input answers may
/// differ between a standalone export and the same run in My session.
fn payload(files: &BTreeMap<String, String>) -> Vec<(String, String)> {
    files
        .iter()
        .filter(|(name, _)| name.as_str() != "manifest.json")
        .map(|(name, data)| (name.clone(), hash(data)))
        .collect()
}

fn metadata(text: &str) -> Result<String> {
    let mut m: Value = serde_json::from_str(text)?;
    let fields = m.as_object_mut().ok_or("manifest is not an object")?;
    fields.remove("input");
    fields.remove("device");
    Ok(hash(serde_json::to_vec(&m)?))
}

/// Convert every session into its prompt split. Returns the number of formulas.
pub fn convert(inputs: &mut Inputs, out: &Path, source: Value) -> Result<usize> {
    let mut counts = Counts::default();
    let mut keys = BTreeSet::new();
    let mut unique = BTreeMap::<_, (String, Vec<Formula>)>::new();
    for files in sessions(inputs, "math")? {
        let manifest = files.get("manifest.json").ok_or("manifest.json missing")?;
        if !keys.insert(hash(manifest)) {
            return Err("the same capture session is in the input twice".into());
        }
        let mut run = Counts::default();
        let batch = session(&files, &mut run)?;
        if !batch.is_empty() {
            let key = payload(&files);
            let meta = metadata(manifest)?;
            if let Some((previous, kept)) = unique.get_mut(&key) {
                if previous != &meta {
                    return Err("conflicting metadata for the same maths capture".into());
                }
                // Choose a stable session id. Never guess which device was
                // used when the two declarations disagree.
                counts.duplicate_sessions += 1;
                counts.duplicate_formulas += batch.len();
                for (old, new) in kept.iter_mut().zip(batch) {
                    if old.input != new.input {
                        old.input = "unknown";
                    }
                    if new.session < old.session {
                        old.session = new.session;
                    }
                }
                continue;
            }
            unique.insert(key, (meta, batch));
        }
        counts.sessions += run.sessions;
        counts.unpublishable_sessions += run.unpublishable_sessions;
        counts.unpublishable += run.unpublishable;
        counts.unconfirmed += run.unconfirmed;
    }
    let mut formulas: Vec<_> = unique.into_values().flat_map(|(_, batch)| batch).collect();
    if counts.sessions == 0 {
        return Err("no maths capture in the input".into());
    }
    // Deterministic order, independent of file names and walk order.
    formulas
        .sort_by(|a, b| (a.split, &a.session, &a.sample).cmp(&(b.split, &b.session, &b.sample)));
    fs::create_dir(out)?;
    let result = write(out, &formulas, &counts, source, inputs);
    if result.is_err() {
        fs::remove_dir_all(out)?;
    }
    result
}

/// One row of a split's index.jsonl. Optional fields only when recorded.
fn index_row(f: &Formula, id: usize, name: &str) -> Value {
    let split = f.split;
    let mut row = json!({
        "id": id, "path": format!("{split}/{name}.inkml"), "reference": format!("{split}/{name}.lg"),
        "prompt": f.prompt, "latex": [f.latex], "strokes": f.ink.strokes.len(),
        "session": f.session, "training": f.training, "input": f.input,
    });
    if let Some(guides) = &f.guides {
        row["guides"] = guides.clone();
    }
    if let Some(reading) = &f.reading {
        row["reading"] = reading.clone();
    }
    if let Some(lang) = &f.lang {
        row["lang"] = json!(lang);
    }
    if let Some(shown) = f.model_shown {
        row["model_shown"] = json!(shown);
    }
    // Copied as written, UTC.
    if let Some(t) = &f.times {
        row["startedAt"] = json!(t.0);
        row["endedAt"] = json!(t.1);
    }
    row
}

fn write(
    out: &Path,
    formulas: &[Formula],
    counts: &Counts,
    source: Value,
    inputs: &Inputs,
) -> Result<usize> {
    let mut indexes = BTreeMap::<&str, String>::new();
    let mut prompts = BTreeMap::<&str, usize>::new();
    let mut versions = BTreeSet::new();
    let mut methods = BTreeMap::<&str, usize>::new();
    let mut langs = BTreeMap::<&str, usize>::new();
    let mut shown = BTreeMap::<&str, usize>::new();
    // Formulas are sorted by split, so identifiers are unique across splits.
    for (n, f) in formulas.iter().enumerate() {
        let id = n + 1;
        let name = format!("{id:08}");
        let dir = out.join(f.split);
        if !indexes.contains_key(f.split) {
            fs::create_dir(&dir)?;
        }
        let region = MathRegion {
            strokes: (0..f.ink.strokes.len() as u32).collect(),
            truth: None,
            result: None,
        };
        let annotation = MathAnnotation {
            regions: vec![region],
        };
        let document = inkcommons_inkml::math::write(
            &f.ink,
            &annotation,
            &[
                ("source", "inkcommons-volunteer-math"),
                ("language", "und"),
                ("prompt", &f.prompt),
                ("latex", &f.latex),
            ],
        )?;
        fs::write(dir.join(format!("{name}.inkml")), document)?;
        let mut graph = LabelGraph::from_latex(&f.latex)?;
        graph.symbols.iter_mut().for_each(|s| s.source = None);
        fs::write(dir.join(format!("{name}.lg")), lg::write(&graph))?;
        let split = f.split;
        let row = index_row(f, id, &name);
        *langs
            .entry(f.lang.as_deref().unwrap_or("absent"))
            .or_default() += 1;
        *shown
            .entry(match f.model_shown {
                None => "absent",
                Some(true) => "true",
                Some(false) => "false",
            })
            .or_default() += 1;
        indexes
            .entry(split)
            .or_default()
            .push_str(&format!("{row}\n"));
        *prompts.entry(&f.prompt).or_default() += 1;
        *methods.entry(f.input).or_default() += 1;
        versions.insert(math_prompts::list_of(&f.prompt).expect("checked prompt"));
    }
    for (split, index) in &indexes {
        fs::write(out.join(split).join("index.jsonl"), index)?;
    }
    fs::write(out.join("LICENSE"), NOTICE)?;
    let count = |split: &str| formulas.iter().filter(|f| f.split == split).count();
    let lists: Vec<Value> = math_prompts::LISTS
        .into_iter()
        .map(|(list, v)| {
            let text = math_prompts::source_in(list, v).expect("known list");
            json!({"list": list, "version": v, "sha256": hash(text),
                   "split": math_prompts::split_in(list, v), "used": versions.contains(&(list, v))})
        })
        .collect();
    let mut manifest = json!({
        "version": 1,
        "kind": "math",
        "format": "math-capture",
        "dataset": source,
        "licence": LICENCE_ID,
        "licence_url": LICENCE_URL,
        "prompts": lists,
        "split": {"rule": "by-prompt-list-v1", "test": count("test"), "train": 0,
                  "valid": count("valid"), "eval-extra": count(math_prompts::EVAL_SPLIT)},
        "reference": "layout-only label graphs of the canonical LaTeX (no stroke assignment)",
        "sessions": counts.sessions,
        "formulas": formulas.len(),
        "excluded": {"unpublishable_sessions": counts.unpublishable_sessions,
                     "unpublishable_formulas": counts.unpublishable,
                     "unconfirmed_formulas": counts.unconfirmed},
        "prompt_counts": prompts,
        "input_methods": methods,
        "langs": langs,
        "model_shown": shown,
        "index_sha256": indexes.iter().map(|(s, i)| (s.to_string(), hash(i))).collect::<BTreeMap<_, _>>(),
        "inputs_sha256": inputs.fingerprint()?,
    });
    if counts.duplicate_sessions > 0 {
        manifest["excluded"]["duplicate_sessions"] = json!(counts.duplicate_sessions);
        manifest["excluded"]["duplicate_formulas"] = json!(counts.duplicate_formulas);
    }
    fs::write(
        out.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)? + "\n",
    )?;
    Ok(formulas.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A store-only ZIP as the capture page writes it.
    fn zip(files: &[(&str, &str)]) -> Vec<u8> {
        let (mut body, mut directory) = (Vec::new(), Vec::new());
        for (name, data) in files {
            let mut local = vec![0x50, 0x4b, 3, 4, 10, 0, 0, 0, 0, 0, 0x21, 0, 0x21, 0];
            local.extend(crc32(data.as_bytes()).to_le_bytes());
            local.extend((data.len() as u32).to_le_bytes());
            local.extend((data.len() as u32).to_le_bytes());
            local.extend((name.len() as u16).to_le_bytes());
            local.extend([0, 0]);
            let mut central = vec![0x50, 0x4b, 1, 2, 10, 0];
            central.extend(&local[4..30]);
            central.extend([0u8; 12]);
            central.extend((body.len() as u32).to_le_bytes());
            central.extend(name.as_bytes());
            body.extend(local);
            body.extend(name.as_bytes());
            body.extend(data.as_bytes());
            directory.extend(central);
        }
        let start = body.len() as u32;
        let size = directory.len() as u32;
        body.extend(directory);
        body.extend([0x50, 0x4b, 5, 6, 0, 0, 0, 0]);
        body.extend((files.len() as u16).to_le_bytes());
        body.extend((files.len() as u16).to_le_bytes());
        body.extend(size.to_le_bytes());
        body.extend(start.to_le_bytes());
        body.extend([0, 0]);
        body
    }

    #[test]
    fn pressure_ranges_must_match_the_ink() {
        let point = |f| inkcommons_recognizer::Point {
            x: 0.0,
            y: 0.0,
            t: Some(0.0),
            pressure: Some(f),
        };
        let ink = Ink {
            strokes: vec![inkcommons_recognizer::Stroke {
                points: vec![point(0.25), point(0.5), point(0.0)],
            }],
        };
        assert!(
            pressure_matches(&json!({}), &ink).is_ok(),
            "older captures have none"
        );
        // The lift point, with pressure 0, is left out of the minimum.
        assert!(pressure_matches(&json!({"pressure": {"min": 0.25, "max": 0.5}}), &ink).is_ok());
        // Captures from before that rule kept it, and still load.
        assert!(pressure_matches(&json!({"pressure": {"min": 0, "max": 0.5}}), &ink).is_ok());
        for bad in [
            json!({"min": 0.25, "max": 0.25}),
            json!({"min": 0, "max": 0.25}),
            json!({"min": 0}),
            json!({"min": 0, "max": 0.5, "mean": 0.2}),
            json!("flat"),
        ] {
            assert!(
                pressure_matches(&json!({ "pressure": bad }), &ink).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn readings_are_optional_and_checked() {
        let truth = "f ( x ) = 3 x - 2";
        assert_eq!(reading(&json!({}), truth).unwrap(), None);
        let good = json!({
            "latex": "f ( x ) = 3 x + 2", "errors": 1, "ter": 1.0 / 9.0, "exact": false,
            "model": {"id": "InkCommons/inkcommons-recognition-preview", "revision": "local"},
            "outputType": "formula", "decoding": {"maxCandidates": 5, "latexPrior": false},
        });
        assert_eq!(
            reading(&json!({ "reading": good }), truth).unwrap(),
            Some(good.clone())
        );
        let mut bad = good;
        bad["exact"] = json!(true);
        let err = reading(&json!({ "reading": bad }), truth).unwrap_err();
        assert!(err.to_string().contains("maths reading"), "{err}");
    }

    #[test]
    fn guides_are_optional_and_checked() {
        assert_eq!(
            guides(&json!({})).unwrap(),
            None,
            "older captures have none"
        );
        let good =
            json!({"xHeight": 40, "lineHeight": 153.85, "baselineY": 107.7, "unit": "CSS px"});
        assert_eq!(
            guides(&json!({ "guides": good })).unwrap(),
            Some(good.clone())
        );
        for (key, value) in [
            ("unit", json!("px")),
            ("xHeight", json!(0)),
            ("xHeight", json!(200)),
            ("lineHeight", json!("153")),
            ("baselineY", json!(null)),
            ("extra", json!(1)),
        ] {
            let mut bad = good.clone();
            bad[key] = value;
            let err = guides(&json!({ "guides": bad })).unwrap_err();
            assert!(err.to_string().contains("guides"), "{bad}");
        }
        assert!(guides(&json!({"guides": [40, 153]})).is_err());
        // The optional paper behind the pad: kept as written when valid.
        let with = |paper: Value| {
            let mut g = good.clone();
            g.as_object_mut()
                .unwrap()
                .extend(paper.as_object().unwrap().clone());
            g
        };
        for paper in [
            json!({"paper": "none"}),
            json!({"paper": "baseline", "paperSize": 40}),
            json!({"paper": "lines", "paperSize": 40}),
            json!({"paper": "grid", "paperSize": 30.24}),
            json!({"paper": "seyes", "paperSize": 30.24, "margin": 2}),
            json!({"paper": "seyes", "margin": 0}),
            json!({"paper": "seyes", "paperSize": 30.24, "margin": 1, "ruling": "fr-seyes-2"}),
            json!({"paper": "lines", "paperSize": 40, "ruling": "de-lineatur-1"}),
            json!({"paper": "grid", "paperSize": 53, "ruling": "cn-tianzige-14"}),
        ] {
            let g = with(paper);
            assert_eq!(guides(&json!({ "guides": g })).unwrap(), Some(g.clone()));
        }
        for paper in [
            json!({"paper": "dots"}),
            json!({"paper": 1}),
            json!({"paper": null}),
            json!({"paper": "grid", "paperSize": 0}),
            json!({"paper": "grid", "paperSize": "30"}),
            json!({"paper": "grid", "paperSize": 2e4}),
            json!({"paper": "none", "paperSize": 30}),
            json!({"paperSize": 30}),
            json!({"paper": "seyes", "margin": 4}),
            json!({"paper": "seyes", "margin": -1}),
            json!({"paper": "seyes", "margin": 1.5}),
            json!({"paper": "seyes", "margin": "1"}),
            json!({"paper": "grid", "paperSize": 30, "margin": 1}),
            json!({"margin": 1}),
            json!({"paper": "lines", "ruling": "fr-seyes-9"}),
            json!({"paper": "none", "ruling": "fr-seyes-2"}),
            json!({"ruling": "fr-seyes-2"}),
            json!({"paper": "lines", "ruling": 1}),
            json!({"paper": "lines", "ruling": null}),
        ] {
            let err = guides(&json!({ "guides": with(paper.clone()) })).unwrap_err();
            assert!(err.to_string().contains("guides"), "{paper}");
        }
    }

    #[test]
    fn input_methods_are_checked_and_default_to_unknown() {
        assert_eq!(input_method(&json!({})).unwrap(), "unknown");
        for method in INPUT_METHODS.iter().filter(|m| **m != "other") {
            let m = json!({"input": {"method": method, "guessed": "mouse"}});
            assert_eq!(input_method(&m).unwrap(), *method);
        }
        let other = json!({"input": {"method": "other", "detail": "Toe", "guessed": "finger"}});
        assert_eq!(input_method(&other).unwrap(), "other");
        for bad in [
            json!("mouse"),
            json!({"method": "pen", "guessed": "mouse"}),
            json!({"method": "mouse"}),
            json!({"method": "mouse", "guessed": "unknown"}),
            json!({"method": "other", "guessed": "mouse"}),
            json!({"method": "other", "detail": "", "guessed": "mouse"}),
            json!({"method": "other", "detail": "a\u{200b}b", "guessed": "mouse"}),
            json!({"method": "other", "detail": "x".repeat(65), "guessed": "mouse"}),
            json!({"method": "mouse", "detail": "x", "guessed": "mouse"}),
            json!({"method": "mouse", "guessed": "mouse", "extra": 1}),
        ] {
            let err = input_method(&json!({ "input": bad })).unwrap_err();
            assert!(err.to_string().contains("input"), "{bad}");
        }
        assert!(short_text("Voice control"));
        assert!(!short_text(" x") && !short_text("a  b") && !short_text("a\nb"));
    }

    /// The Evaluate fixture session with its first formula rewritten as
    /// prompt e13 (`4^{-1} = 0.25`), written as `latex`, with extra sample keys.
    fn decimal_session(latex: &str, extra: Value) -> BTreeMap<String, String> {
        let old = r"2 y + 5 \leq 1 3";
        let mut m: Value = serde_json::from_str(include_str!(
            "../tests/data/math-capture/eval/manifest.json"
        ))
        .unwrap();
        m["samples"][0]["prompt"] = json!("e13");
        m["samples"][0]["latex"] = json!(latex);
        for (k, v) in extra.as_object().unwrap() {
            m["samples"][0][k] = v.clone();
        }
        let refs = include_str!("../tests/data/math-capture/eval/refs.tsv")
            .replace(&format!("e03\t{old}"), &format!("e13\t{latex}"));
        let ink = include_str!("../tests/data/math-capture/eval/formula-0001.inkml")
            .replace(&format!(">{old}<"), &format!(">{latex}<"))
            .replace(">e03<", ">e13<");
        BTreeMap::from([
            ("manifest.json".to_string(), m.to_string()),
            ("refs.tsv".to_string(), refs),
            ("formula-0001.inkml".to_string(), ink),
            (
                "formula-0002.inkml".to_string(),
                include_str!("../tests/data/math-capture/eval/formula-0002.inkml").into(),
            ),
            (
                "formula-0003.inkml".to_string(),
                include_str!("../tests/data/math-capture/eval/formula-0003.inkml").into(),
            ),
        ])
    }

    #[test]
    fn list_four_samples_take_the_split_of_their_prompt() {
        // The Evaluate fixture session rewritten as a list 4 session: one dev
        // prompt (u20) and two test prompts (u58, u60).
        let list = math_prompts::list_in(math_prompts::LIST_ID, 4).unwrap();
        let mut m: Value = serde_json::from_str(include_str!(
            "../tests/data/math-capture/eval/manifest.json"
        ))
        .unwrap();
        m["prompts"] = json!({"list": math_prompts::LIST_ID, "version": 4,
                              "sha256": hash(math_prompts::LIST_V4)});
        let mut refs = String::new();
        let mut files = BTreeMap::new();
        for (i, (old, new)) in [("e03", "u20"), ("e17", "u58"), ("e29", "u60")]
            .into_iter()
            .enumerate()
        {
            let file = format!("formula-{:04}.inkml", i + 1);
            let latex = &list.get(new).unwrap().canonical;
            let ink = match i {
                0 => include_str!("../tests/data/math-capture/eval/formula-0001.inkml"),
                1 => include_str!("../tests/data/math-capture/eval/formula-0002.inkml"),
                _ => include_str!("../tests/data/math-capture/eval/formula-0003.inkml"),
            };
            let old_latex = m["samples"][i]["latex"].as_str().unwrap().to_string();
            m["samples"][i]["prompt"] = json!(new);
            m["samples"][i]["latex"] = json!(latex);
            m["samples"][i].as_object_mut().unwrap().remove("reading");
            refs.push_str(&format!("formula-{:04}\t{new}\t{latex}\n", i + 1));
            let ink = ink
                .replace(&format!(">{old_latex}<"), &format!(">{latex}<"))
                .replace(&format!(">{old}<"), &format!(">{new}<"));
            files.insert(file, ink);
        }
        files.insert("manifest.json".into(), m.to_string());
        files.insert("refs.tsv".into(), refs);
        let out = session(&files, &mut Counts::default()).unwrap();
        let splits: Vec<_> = out.iter().map(|f| (f.prompt.as_str(), f.split)).collect();
        assert_eq!(splits, [("u20", "valid"), ("u58", "test"), ("u60", "test")]);
    }

    #[test]
    fn decimals_follow_the_page_language_and_are_kept_as_written() {
        let prompt = "4 ^ { - 1 } = 0 . 2 5";
        let french = "4 ^ { - 1 } = 0 , 2 5";
        let convert = |latex: &str, extra: Value| {
            session(&decimal_session(latex, extra), &mut Counts::default())
        };
        for (latex, extra) in [
            (prompt, json!({})),
            (french, json!({})),
            (prompt, json!({"lang": "en"})),
            (french, json!({"lang": "fr", "model_shown": false})),
            (prompt, json!({"lang": "en", "model_shown": true})),
        ] {
            let out = convert(latex, extra.clone()).unwrap();
            assert_eq!(out.len(), 3, "{extra}");
            let f = &out[0];
            assert_eq!(f.latex, latex, "kept exactly as written");
            assert_eq!(f.lang.as_deref(), extra["lang"].as_str());
            assert_eq!(f.model_shown, extra["model_shown"].as_bool());
            // The other formulas have no decimal: one form for both languages.
            assert_eq!(out[1].lang, None);
            let row = index_row(f, 1, "00000001");
            assert_eq!(row["latex"], json!([latex]));
            assert_eq!(row.get("lang"), extra.get("lang"));
            assert_eq!(row.get("model_shown"), extra.get("model_shown"));
        }
        for (latex, extra, why) in [
            (prompt, json!({"lang": "fr"}), "decimal separator"),
            (french, json!({"lang": "en"}), "decimal separator"),
            (
                "4 ^ { - 1 } = 0 { , } 2 5",
                json!({}),
                "differs from the prompt list",
            ),
            (prompt, json!({"lang": "de"}), "lang"),
            (prompt, json!({"lang": null}), "lang"),
            (prompt, json!({"model_shown": "yes"}), "model_shown"),
            (prompt, json!({"model_shown": 0}), "model_shown"),
        ] {
            let err = match convert(latex, extra.clone()) {
                Ok(_) => panic!("{extra}: accepted"),
                Err(e) => e.to_string(),
            };
            assert!(err.contains(why), "{extra}: {err}");
        }
    }

    #[test]
    fn writing_times_are_checked_against_the_ink_and_copied() {
        let dev = |edit: &dyn Fn(&mut Value, &mut String)| {
            let mut m: Value =
                serde_json::from_str(include_str!("../tests/data/math-capture/dev/manifest.json"))
                    .unwrap();
            let mut ink =
                include_str!("../tests/data/math-capture/dev/formula-0001.inkml").to_string();
            edit(&mut m, &mut ink);
            let files = BTreeMap::from([
                ("manifest.json".to_string(), m.to_string()),
                (
                    "refs.tsv".to_string(),
                    include_str!("../tests/data/math-capture/dev/refs.tsv").into(),
                ),
                ("formula-0001.inkml".to_string(), ink),
                (
                    "formula-0002.inkml".to_string(),
                    include_str!("../tests/data/math-capture/dev/formula-0002.inkml").into(),
                ),
            ]);
            session(&files, &mut Counts::default()).map_err(|e| e.to_string())
        };
        let out = dev(&|_, _| {}).unwrap();
        let row = index_row(&out[0], 1, "00000001");
        assert_eq!(row["startedAt"], "2026-12-19T09:00:00.000Z");
        assert_eq!(row["endedAt"], "2026-12-19T09:00:02.274Z");
        let stamp = "\n    <timestamp xml:id=\"start\" timeString=\"2026-12-19T09:00:00.000Z\"/>";
        // Without times anywhere: accepted, no columns.
        let out = dev(&|m, ink| {
            let s = m["samples"][0].as_object_mut().unwrap();
            s.remove("startedAt");
            s.remove("endedAt");
            *ink = ink.replace(stamp, "");
        })
        .unwrap();
        assert!(index_row(&out[0], 1, "00000001").get("startedAt").is_none());
        type Edit = fn(&mut Value, &mut String);
        let cases: [(Edit, &str); 6] = [
            (
                |m, _| m["samples"][0]["startedAt"] = json!("2026-12-19T09:00:00Z"),
                "startedAt",
            ),
            (
                |m, _| {
                    m["samples"][0].as_object_mut().unwrap().remove("endedAt");
                },
                "both or neither",
            ),
            (
                |m, _| m["samples"][0]["endedAt"] = json!("2026-12-18T09:00:00.000Z"),
                "before startedAt",
            ),
            (
                |_, ink| *ink = ink.replace("09:00:00.000Z", "09:00:00.001Z"),
                "differs from startedAt",
            ),
            (
                |_, ink| *ink = ink.replace("    <timestamp", "    <!-- --><timestamp-x"),
                "no timestamp",
            ),
            (
                |m, _| {
                    let s = m["samples"][0].as_object_mut().unwrap();
                    s.remove("startedAt");
                    s.remove("endedAt");
                },
                "without startedAt",
            ),
        ];
        for (i, (edit, why)) in cases.into_iter().enumerate() {
            let Err(err) = dev(&edit) else {
                panic!("case {i}: accepted")
            };
            assert!(err.contains(why), "case {i}: {err}");
        }
    }

    #[test]
    fn crc_matches_the_reference_value() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn the_writer_profile_is_checked_and_left_out_of_the_corpus() {
        let dev = |writer: Value| {
            let mut m: Value =
                serde_json::from_str(include_str!("../tests/data/math-capture/dev/manifest.json"))
                    .unwrap();
            m["writer"] = writer;
            let files = BTreeMap::from([
                ("manifest.json".to_string(), m.to_string()),
                (
                    "refs.tsv".to_string(),
                    include_str!("../tests/data/math-capture/dev/refs.tsv").into(),
                ),
                (
                    "formula-0001.inkml".to_string(),
                    include_str!("../tests/data/math-capture/dev/formula-0001.inkml").into(),
                ),
                (
                    "formula-0002.inkml".to_string(),
                    include_str!("../tests/data/math-capture/dev/formula-0002.inkml").into(),
                ),
            ]);
            session(&files, &mut Counts::default()).map_err(|e| e.to_string())
        };
        let out = dev(json!({"version": 1, "learnedIn": "DE", "handedness": "left"})).unwrap();
        let row = index_row(&out[0], 1, "00000001").to_string();
        assert!(
            !row.contains("learnedIn") && !row.contains("handedness"),
            "{row}"
        );
        assert!(dev(json!({"version": 1})).is_ok());
        let err = dev(json!({"version": 1, "handedness": "ambidextrous"}))
            .err()
            .unwrap();
        assert!(err.contains("writer handedness"), "{err}");
    }

    #[test]
    fn the_capture_zip_dialect_is_read_and_checked() {
        let files = [
            ("formula-0001.inkml", "<ink/>"),
            ("refs.tsv", "formula-0001\tm01\t2 x + 3 = 7\n"),
            ("manifest.json", "{}"),
        ];
        let bytes = zip(&files);
        let read = unzip(&bytes).unwrap();
        assert_eq!(read.len(), 3);
        assert_eq!(read["refs.tsv"], files[1].1);
        // A flipped data byte fails the CRC.
        let mut bad = bytes.clone();
        bad[30 + "formula-0001.inkml".len()] ^= 1;
        assert!(unzip(&bad).unwrap_err().to_string().contains("CRC"));
        // Unknown names are refused, even inside a valid archive.
        let other = zip(&[
            ("../x.inkml", "a"),
            ("refs.tsv", ""),
            ("manifest.json", "{}"),
        ]);
        assert!(unzip(&other).unwrap_err().to_string().contains("file name"));
        assert!(unzip(&bytes[..bytes.len() - 1]).is_err());
    }
}
