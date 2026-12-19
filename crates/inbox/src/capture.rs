//! Check the content of a capture ZIP: the word capture and evaluation pages
//! (manifest v1 and v2, `crates/wasm/js/collection.mjs`) and the maths
//! capture (`docs/data/math-capture.md`). The InkML goes through the
//! repository's parser; nothing in the archive is executed or followed.
use inkcommons_eval::math_prompts::{self, LIST_ID};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub const LICENCE_ID: &str = "CC-BY-4.0";
pub const LICENCE_URL: &str = "https://creativecommons.org/licenses/by/4.0/legalcode.en";
pub const INPUT_METHODS: [&str; 6] = [
    "finger",
    "stylus-screen",
    "pen-tablet",
    "mouse",
    "trackpad",
    "other",
];
const POINTER_TYPES: [&str; 4] = ["pen", "touch", "mouse", "unknown"];
const OUTPUT_TYPES: [&str; 5] = ["auto", "text", "number", "alphanumeric", "inline-math"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Words,
    Math,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Words => "words",
            Kind::Math => "math",
        }
    }
}

/// One sample, as needed for reports and the private word index.
#[derive(Clone, Debug)]
pub struct Sample {
    pub id: String,
    pub prompt: String,
    /// Reference text (words) or canonical LaTeX (maths).
    pub text: String,
    pub confirmed: bool,
    pub strokes: usize,
    /// Edit distance and CER of the evaluate page's reading, if any.
    pub reading: Option<(u64, f64)>,
}

#[derive(Clone, Debug)]
pub struct Run {
    pub set: String,
    pub count: u64,
    pub exact: u64,
    pub cer: f64,
}

/// A checked capture.
#[derive(Clone, Debug)]
pub struct Capture {
    pub kind: Kind,
    pub manifest_version: u64,
    /// `fr`, `en` or `custom` for words; `math-v1`, `math-v2` or `math-v3` for maths.
    pub list: String,
    pub language: String,
    pub device: String,
    pub input: String,
    pub guessed: Option<String>,
    pub credit: String,
    /// Named credit, private: goes to CONSENT.md only.
    pub name: Option<String>,
    pub evaluation: bool,
    pub training: bool,
    pub licence: bool,
    pub publishable: bool,
    pub samples: Vec<Sample>,
    pub run: Option<Run>,
    pub pressure: Option<(f32, f32)>,
    /// Maths only: split of the prompt list (`test` or `valid`).
    pub split: Option<&'static str>,
}

impl Capture {
    /// Set or list name used in folder names: the run's set, else the list.
    pub fn set_name(&self) -> String {
        match (&self.run, self.kind) {
            (Some(run), Kind::Words) => run.set.clone(),
            _ => self.list.clone(),
        }
    }

    pub fn confirmed(&self) -> usize {
        self.samples.iter().filter(|s| s.confirmed).count()
    }
}

type Check<T> = Result<T, String>;

fn ensure(valid: bool, what: &str) -> Check<()> {
    if valid {
        Ok(())
    } else {
        Err(what.to_string())
    }
}

fn keys(value: &Value, allowed: &[&str]) -> bool {
    value
        .as_object()
        .is_some_and(|o| o.keys().all(|k| allowed.contains(&k.as_str())))
}

fn has(object: &Map<String, Value>, key: &str) -> bool {
    object.contains_key(key)
}

/// A short free text as written by the pages: 1 to 64 characters, no control
/// or format characters, no leading, trailing or double spaces.
pub fn short_text(text: &str) -> bool {
    let count = text.chars().count();
    (1..=64).contains(&count)
        && text.trim() == text
        && !text.contains("  ")
        && !text.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{feff}' | '\u{e000}'..='\u{f8ff}')
        })
}

fn plain(text: &str, max: usize) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= max
        && !text
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'))
}

fn finite(v: &Value, min: f64, max: f64) -> Option<f64> {
    v.as_f64()
        .filter(|x| x.is_finite() && *x >= min && *x <= max)
}

fn text<'a>(files: &'a BTreeMap<String, Vec<u8>>, name: &str) -> Check<&'a str> {
    let bytes = files.get(name).ok_or_else(|| format!("{name} missing"))?;
    std::str::from_utf8(bytes).map_err(|_| format!("{name} is not UTF-8"))
}

fn contributor(m: &Map<String, Value>) -> Check<(String, Option<String>, bool, bool)> {
    let Some(c) = m.get("contributor") else {
        // Version 1: a personal, anonymous export.
        return Ok(("anonymous".into(), None, false, false));
    };
    let uses = &c["uses"];
    let (Some(evaluation), Some(training)) =
        (uses["evaluation"].as_bool(), uses["training"].as_bool())
    else {
        return Err("contributor uses".into());
    };
    let credit = c["credit"].as_str().unwrap_or_default();
    ensure(
        keys(c, &["version", "credit", "name", "uses"])
            && keys(uses, &["evaluation", "training"])
            && c["version"] == 1
            && (evaluation || !training)
            && matches!(credit, "anonymous" | "named")
            && (credit == "named") == c.get("name").is_some(),
        "contributor",
    )?;
    let name = match c.get("name") {
        Some(n) => Some(
            n.as_str()
                .filter(|n| short_text(n))
                .ok_or("contributor name")?
                .to_string(),
        ),
        None => None,
    };
    Ok((credit.into(), name, evaluation, training))
}

/// Accepted licence, and the check of `publishable` against it.
fn licence(m: &Map<String, Value>, evaluation: bool, always: bool) -> Check<bool> {
    if !always && !has(m, "licence") && !has(m, "publishable") {
        return Ok(false);
    }
    let accepted = match m.get("licence") {
        None if !always => false,
        None => return Err("licence missing".into()),
        Some(l) => {
            ensure(
                keys(l, &["id", "url", "accepted"])
                    && l["id"] == LICENCE_ID
                    && l["url"] == LICENCE_URL,
                "licence",
            )?;
            l["accepted"].as_bool().ok_or("licence")?
        }
    };
    // Recompute: never trust the flag alone.
    ensure(
        m.get("publishable") == Some(&Value::Bool(accepted && evaluation)),
        "publishable flag disagrees with licence and uses",
    )?;
    Ok(accepted)
}

fn input(m: &Map<String, Value>) -> Check<(String, Option<String>)> {
    let Some(input) = m.get("input") else {
        return Ok(("unknown".into(), None));
    };
    let known = |v: &Value| INPUT_METHODS.iter().find(|&&k| v == k).copied();
    let method = known(&input["method"]);
    let guessed = known(&input["guessed"]);
    ensure(
        keys(input, &["method", "detail", "guessed"])
            && method.is_some()
            && guessed.is_some()
            && (method == Some("other")) == input.get("detail").is_some()
            && input
                .get("detail")
                .is_none_or(|d| d.as_str().is_some_and(short_text)),
        "input method",
    )?;
    Ok((method.unwrap().into(), guessed.map(Into::into)))
}

fn units(m: &Map<String, Value>) -> Check<()> {
    ensure(
        m.get("units")
            == Some(
                &json!({"X": "CSS px", "Y": "CSS px", "T": "ms from first point of sample",
                            "F": "PointerEvent.pressure"}),
            ),
        "units",
    )
}

fn pointer_types(s: &Value) -> Check<usize> {
    let p = s["pointerTypes"].as_array().ok_or("pointer types")?;
    ensure(
        p.iter().all(|t| POINTER_TYPES.iter().any(|k| t == *k)),
        "pointer types",
    )?;
    Ok(p.len())
}

/// The optional pad guide geometry of a sample, in ink coordinates (CSS px):
/// `{ xHeight, lineHeight, baselineY, unit }`. Kept as written in the ZIP.
fn guides(s: &Value) -> Check<()> {
    let Some(g) = s.get("guides") else {
        return Ok(());
    };
    let number = |key: &str, lo: f64, hi: f64| {
        g[key]
            .as_f64()
            .filter(|v| v.is_finite() && (lo..=hi).contains(v))
    };
    let (x, line) = (
        number("xHeight", 1e-3, 1e4),
        number("lineHeight", 1e-3, 1e4),
    );
    ensure(
        keys(g, &["xHeight", "lineHeight", "baselineY", "unit"])
            && g["unit"] == "CSS px"
            && x.zip(line).is_some_and(|(x, l)| x <= l)
            && number("baselineY", -1e6, 1e6).is_some(),
        "guides",
    )
}

/// Parse one InkML document and check its annotations and stroke count.
fn ink(
    files: &BTreeMap<String, Vec<u8>>,
    file: &str,
    annotations: &[(&str, &str)],
    strokes: usize,
    pressure: &mut Option<(f32, f32)>,
) -> Check<usize> {
    let doc = inkcommons_inkml::read(text(files, file)?).map_err(|e| format!("{file}: {e}"))?;
    for (kind, value) in annotations {
        ensure(
            doc.annotation(kind) == Some(value),
            &format!("{file}: annotation {kind} differs from the manifest"),
        )?;
    }
    ensure(
        !doc.ink.strokes.is_empty()
            && doc.ink.strokes.len() == strokes
            && doc.ink.strokes.iter().all(|s| !s.points.is_empty()),
        &format!("{file}: strokes"),
    )?;
    // The range while writing, without lift points (pressure 0). A sample with
    // no pressure at all (0, 0) does not lower another sample's range.
    if let Some((lo, hi)) = doc.ink.pressure_range() {
        *pressure = Some(match *pressure {
            None => (lo, hi),
            Some((0.0, 0.0)) => (lo, hi),
            Some(range) if (lo, hi) == (0.0, 0.0) => range,
            Some((a, b)) => (a.min(lo), b.max(hi)),
        });
    }
    Ok(doc.ink.strokes.len())
}

/// The optional reading after adapting the model to the writer: a reading by
/// the same model and reading type as `reading`, with `adapter`, the SHA-256
/// of the personal adapter file, the same for every sample, and `split`,
/// "train" or "heldout". The adapter file itself never comes in a ZIP.
fn adapted_reading(v: &Value, base: &Value, adapter: &mut Option<String>) -> Check<()> {
    let object = v.as_object().ok_or("adapted reading")?;
    let hash = v["adapter"]
        .as_str()
        .filter(|h| h.len() == 64 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .ok_or("adapted reading")?;
    let mut rest = object.clone();
    rest.remove("adapter");
    rest.remove("split");
    reading(&Value::Object(rest)).map_err(|_| "adapted reading".to_string())?;
    ensure(
        matches!(v["split"].as_str(), Some("train" | "heldout"))
            && base.is_object()
            && v["model"] == base["model"]
            && v["outputType"] == base["outputType"]
            && adapter.get_or_insert_with(|| hash.to_string()) == hash,
        "adapted reading",
    )
}

fn reading(v: &Value) -> Check<(u64, f64)> {
    let model = &v["model"];
    let id_ok = model["id"].as_str().is_some_and(|id| {
        let mut parts = id.split('/');
        let ok = |p: Option<&str>| {
            p.is_some_and(|p| {
                !p.is_empty()
                    && p.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
            })
        };
        ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
    });
    let revision_ok = model["revision"].as_str().is_some_and(|r| {
        r == "local"
            || (r.len() == 40
                && r.bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()))
    });
    let errors = v["errors"].as_u64();
    let cer = finite(&v["cer"], 0.0, f64::INFINITY);
    let decoding_ok = v["decoding"].as_object().is_some_and(|d| d.len() <= 16);
    ensure(
        keys(
            v,
            &["text", "errors", "cer", "model", "outputType", "decoding"],
        ) && v["text"]
            .as_str()
            .is_some_and(|t| t.chars().count() <= 256 && !t.chars().any(char::is_control))
            && errors.is_some()
            && cer.is_some()
            && keys(model, &["id", "revision"])
            && id_ok
            && revision_ok
            && OUTPUT_TYPES.iter().any(|t| v["outputType"] == *t)
            && decoding_ok,
        "reading",
    )?;
    Ok((errors.unwrap(), cer.unwrap()))
}

fn iso_time(at: &str) -> bool {
    let b = at.as_bytes();
    b.len() == 24
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            19 => *c == b'.',
            23 => *c == b'Z',
            _ => c.is_ascii_digit(),
        })
}

fn run(v: &Value, samples: &[Sample]) -> Check<Run> {
    let set = v["set"].as_str().unwrap_or_default();
    let set_ok = (1..=32).contains(&set.len())
        && set.as_bytes()[0].is_ascii_lowercase()
        && set.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
    let count = v["count"].as_u64();
    let exact = v["exact"].as_u64();
    let cer = finite(&v["cer"], 0.0, f64::INFINITY);
    let threshold = &v["threshold"];
    ensure(
        keys(
            v,
            &[
                "at",
                "set",
                "count",
                "skipped",
                "exact",
                "cer",
                "threshold",
                "low",
            ],
        ) && v["at"].as_str().is_some_and(iso_time)
            && set_ok
            && count == Some(samples.len() as u64)
            && samples.iter().all(|s| s.reading.is_some())
            && v["skipped"].as_u64().is_some()
            && exact.is_some_and(|e| Some(e) <= count)
            && cer.is_some()
            && keys(threshold, &["exact", "cer"])
            && finite(&threshold["exact"], 0.0, 1.0).is_some()
            && finite(&threshold["cer"], 0.0, 1.0).is_some()
            && v["low"].is_boolean(),
        "run summary",
    )?;
    Ok(Run {
        set: set.into(),
        count: count.unwrap(),
        exact: exact.unwrap(),
        cer: cer.unwrap(),
    })
}

fn words(files: &BTreeMap<String, Vec<u8>>, m: &Map<String, Value>) -> Check<Capture> {
    let version = m.get("version").and_then(Value::as_u64).unwrap_or(0);
    let manifest = Value::Object(m.clone());
    ensure(
        keys(
            &manifest,
            &[
                "version",
                "list",
                "language",
                "device",
                "input",
                "units",
                "samples",
                "contributor",
                "licence",
                "publishable",
                "run",
            ],
        ),
        "manifest fields",
    )?;
    ensure(
        match version {
            1 => ["contributor", "licence", "publishable", "input", "run"]
                .iter()
                .all(|k| !has(m, k)),
            2 => has(m, "contributor"),
            _ => false,
        },
        "manifest version",
    )?;
    let list = m["list"].as_str().unwrap_or_default();
    let device = m["device"].as_str().unwrap_or_default();
    ensure(
        matches!(list, "fr" | "en" | "custom")
            && matches!(device, "unspecified" | "computer" | "phone" | "tablet"),
        "list or device",
    )?;
    let language = if list == "custom" { "und" } else { list };
    ensure(m["language"] == language, "language")?;
    units(m)?;
    let (credit, name, evaluation, training) = contributor(m)?;
    let licence = licence(m, evaluation, false)?;
    let (input, guessed) = input(m)?;
    let entries = m["samples"].as_array().ok_or("samples")?;
    ensure(
        !entries.is_empty() && entries.len() + 2 == files.len(),
        "sample count does not match the files",
    )?;
    ensure(
        files.keys().all(|f| !f.starts_with("formula-")),
        "maths files in a words ZIP",
    )?;
    let refs: Vec<&str> = text(files, "refs.tsv")?.split('\n').collect();
    ensure(
        refs.len() == entries.len() + 1 && refs.last() == Some(&""),
        "refs.tsv lines",
    )?;
    let mut pressure = None;
    let mut adapter = None;
    let mut samples = Vec::new();
    for (i, s) in entries.iter().enumerate() {
        let id = format!("word-{:04}", i + 1);
        let file = format!("{id}.inkml");
        ensure(
            keys(
                s,
                &[
                    "id",
                    "file",
                    "prompt",
                    "corrected",
                    "pointerTypes",
                    "guides",
                    "reading",
                    "adaptedReading",
                ],
            ) && s["id"] == id.as_str()
                && s["file"] == file.as_str(),
            &format!("sample {}", i + 1),
        )?;
        let prompt = s["prompt"]
            .as_str()
            .filter(|p| plain(p, 256))
            .ok_or_else(|| format!("{id}: prompt"))?;
        let truth = refs[i]
            .strip_prefix(&format!("{id}\t"))
            .filter(|t| plain(t, 256))
            .ok_or_else(|| format!("{id}: reference"))?;
        ensure(
            s["corrected"] == (truth != prompt),
            &format!("{id}: corrected flag"),
        )?;
        let pointers = pointer_types(s).map_err(|e| format!("{id}: {e}"))?;
        guides(s).map_err(|e| format!("{id}: {e}"))?;
        let strokes = ink(
            files,
            &file,
            &[
                ("truth", truth),
                ("source", "inkcommons-capture"),
                ("language", language),
            ],
            pointers,
            &mut pressure,
        )?;
        let reading = match s.get("reading") {
            Some(r) => Some(reading(r).map_err(|e| format!("{id}: {e}"))?),
            None => None,
        };
        if let Some(a) = s.get("adaptedReading") {
            adapted_reading(a, &s["reading"], &mut adapter).map_err(|e| format!("{id}: {e}"))?;
        }
        samples.push(Sample {
            id,
            prompt: prompt.into(),
            text: truth.into(),
            confirmed: true,
            strokes,
            reading,
        });
    }
    let run = match m.get("run") {
        Some(r) => Some(run(r, &samples)?),
        None => None,
    };
    Ok(Capture {
        kind: Kind::Words,
        manifest_version: version,
        list: list.into(),
        language: language.into(),
        device: device.into(),
        input,
        guessed,
        credit,
        name,
        evaluation,
        training,
        licence,
        publishable: licence && evaluation,
        samples,
        run,
        pressure,
        split: None,
    })
}

fn math(files: &BTreeMap<String, Vec<u8>>, m: &Map<String, Value>) -> Check<Capture> {
    let manifest = Value::Object(m.clone());
    ensure(
        keys(
            &manifest,
            &[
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
                "confirmation",
                "samples",
            ],
        ) && m["version"] == 1
            && m["language"] == "und"
            && m["confirmation"] == "formula",
        "maths manifest version or fields",
    )?;
    let device = m
        .get("device")
        .and_then(Value::as_str)
        .filter(|d| matches!(*d, "unspecified" | "computer" | "phone" | "tablet"))
        .ok_or("device")?;
    // The prompt list decides the split: list 1 is test, list 2 dev (valid).
    let prompts = &m["prompts"];
    let version = prompts["version"].as_u64().unwrap_or(0) as u32;
    let split = math_prompts::split(version);
    ensure(
        keys(prompts, &["list", "version", "sha256"])
            && prompts["list"] == LIST_ID
            && split.is_some(),
        "prompt list name or version",
    )?;
    let source = math_prompts::source(version).expect("checked");
    let digest = format!("{:x}", Sha256::digest(source));
    ensure(
        prompts["sha256"] == digest.as_str(),
        "prompt list sha256 differs from this repository's list",
    )?;
    units(m)?;
    ensure(has(m, "contributor"), "contributor")?;
    let (credit, name, evaluation, training) = contributor(m)?;
    let licence = licence(m, evaluation, true)?;
    let (input, guessed) = input(m)?;
    let entries = m["samples"].as_array().ok_or("samples")?;
    ensure(
        !entries.is_empty() && entries.len() + 2 == files.len(),
        "sample count does not match the files",
    )?;
    ensure(
        files.keys().all(|f| !f.starts_with("word-")),
        "word files in a maths ZIP",
    )?;
    let refs: Vec<&str> = text(files, "refs.tsv")?.lines().collect();
    ensure(refs.len() == entries.len(), "refs.tsv lines")?;
    let list = math_prompts::list_version(version).expect("checked");
    let mut pressure = None;
    let mut samples = Vec::new();
    for (i, s) in entries.iter().enumerate() {
        let id = format!("formula-{:04}", i + 1);
        let file = format!("{id}.inkml");
        ensure(
            keys(
                s,
                &[
                    "id",
                    "file",
                    "prompt",
                    "latex",
                    "confirmed",
                    "pointerTypes",
                    "guides",
                ],
            ) && s["id"] == id.as_str()
                && s["file"] == file.as_str()
                && s["confirmed"].is_boolean(),
            &format!("sample {}", i + 1),
        )?;
        let prompt = s["prompt"]
            .as_str()
            .ok_or_else(|| format!("{id}: prompt"))?;
        let latex = s["latex"].as_str().ok_or_else(|| format!("{id}: latex"))?;
        let expected = list
            .get(prompt)
            .ok_or_else(|| format!("{id}: prompt {prompt:?} is not in list v{version}"))?;
        ensure(
            latex == expected.canonical,
            &format!("{id}: LaTeX differs from the prompt list"),
        )?;
        ensure(
            refs[i] == format!("{id}\t{prompt}\t{latex}"),
            &format!("{id}: refs.tsv"),
        )?;
        let pointers = pointer_types(s).map_err(|e| format!("{id}: {e}"))?;
        guides(s).map_err(|e| format!("{id}: {e}"))?;
        let confirmed = s["confirmed"] == true;
        // As the corpus loader: only confirmed formulas are read.
        let strokes = if confirmed {
            ink(
                files,
                &file,
                &[
                    ("truth", latex),
                    ("prompt", prompt),
                    ("source", "inkcommons-math-capture"),
                ],
                pointers,
                &mut pressure,
            )?
        } else {
            pointers
        };
        samples.push(Sample {
            id,
            prompt: prompt.into(),
            text: latex.into(),
            confirmed,
            strokes,
            reading: None,
        });
    }
    Ok(Capture {
        kind: Kind::Math,
        manifest_version: 1,
        list: format!("math-v{version}"),
        language: "und".into(),
        device: device.into(),
        input,
        guessed,
        credit,
        name,
        evaluation,
        training,
        licence,
        publishable: licence && evaluation,
        samples,
        run: None,
        pressure,
        split,
    })
}

/// Check a capture read from a ZIP.
pub fn parse(files: &BTreeMap<String, Vec<u8>>) -> Check<Capture> {
    let manifest: Value = serde_json::from_str(text(files, "manifest.json")?)
        .map_err(|e| format!("manifest.json: {e}"))?;
    let m = manifest.as_object().ok_or("manifest is not an object")?;
    files.get("refs.tsv").ok_or("refs.tsv missing")?;
    if m.get("kind").is_some() {
        ensure(m["kind"] == "math", "unknown capture kind")?;
        math(files, m)
    } else {
        words(files, m)
    }
}
