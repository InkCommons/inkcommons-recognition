//! Check the content of a capture ZIP: the word capture and evaluation pages
//! (manifest v1 and v2, `crates/wasm/js/collection.mjs`) and the maths
//! capture (`docs/data/math-capture.md`). The InkML goes through the
//! repository's parser; nothing in the archive is executed or followed.
use inkcommons_eval::{
    capture_times, decimals, line_prompts, math_prompts, math_reading, multiline_prompts,
    multiline_score, writer_profile,
};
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
/// Categories of the text prompt pools (data/prompts/text-v2); a draw may also be "mixed".
const PROMPT_CATEGORIES: [&str; 5] = ["letters", "words", "sentences", "numbers", "symbols"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Words,
    Math,
    Multiline,
    Line,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Words => "words",
            Kind::Math => "math",
            Kind::Multiline => "multiline",
            Kind::Line => "line",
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
    /// Edit distance and error rate of the evaluate page's reading, if any:
    /// characters and CER for words, LaTeX tokens and token error rate for maths.
    pub reading: Option<(u64, f64)>,
    /// Multi-line and maths list 4 only: the corpus split of the sample's prompt, `valid`
    /// (dev prompts) or `test`.
    pub split: Option<&'static str>,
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
    /// `fr`, `en` or `custom` for words; `math-v1` to `math-v5` or `math-eval-v1` for maths.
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
    /// Strokes the browser reported as `mouse` whose pressure comes from a pen
    /// (`pen_pressure`): a pen tablet whose driver sends mouse events. The
    /// manifest's `pointerTypes` stay as the browser gave them.
    pub pen_as_mouse: usize,
    /// Maths only: split of the prompt list (`test`, `valid`, or `eval-extra`
    /// for the Evaluate page's list, never used for selection or testing).
    pub split: Option<&'static str>,
    /// Optional writer profile (ADR 0042): `None` when the manifest does not
    /// have the key (not asked); an empty profile when the writer skipped
    /// every question.
    pub writer: Option<writer_profile::Profile>,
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
/// `{ xHeight, lineHeight, baselineY, unit }`, and optionally the paper shown
/// behind the pad: `paper`, `paperSize` (only with a paper other than
/// `none`) and `margin` (only with `seyes`). Kept as written in the ZIP.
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
    let paper = g.get("paper");
    let ruled = paper.is_some_and(|p| p != "none");
    let paper_ok = paper.is_none_or(|p| {
        ["none", "baseline", "lines", "grid", "seyes"]
            .iter()
            .any(|k| p == *k)
    });
    let size_ok =
        g.get("paperSize").is_none() || (ruled && number("paperSize", 1e-3, 1e4).is_some());
    let margin_ok = g.get("margin").is_none()
        || (paper.is_some_and(|p| p == "seyes") && g["margin"].as_u64().is_some_and(|m| m <= 3));
    // A catalogue ruling (inkcommons-core) shown behind the pad: a known id,
    // with `paper` set to the closest of the five papers, never `none`.
    let ruling_ok =
        g.get("ruling").is_none() || (ruled && inkcommons_eval::rulings::known(&g["ruling"]));
    ensure(
        keys(
            g,
            &[
                "xHeight",
                "lineHeight",
                "baselineY",
                "unit",
                "paper",
                "paperSize",
                "margin",
                "ruling",
            ],
        ) && g["unit"] == "CSS px"
            && x.zip(line).is_some_and(|(x, l)| x <= l)
            && number("baselineY", -1e6, 1e6).is_some()
            && paper_ok
            && size_ok
            && margin_ok
            && ruling_ok,
        "guides",
    )
}

/// The optional `pressure` of a sample, `{ min, max }`: its form, and, when
/// the ink was read, the range of the ink while writing (`Ink::pressure_range`,
/// without lift points) or the earlier definition with every point. Same
/// rule as `pressureOf` in collection.mjs and the maths capture.
fn sample_pressure(s: &Value, ranges: Option<[(f32, f32); 2]>) -> Check<()> {
    let Some(p) = s.get("pressure") else {
        return Ok(());
    };
    let value = |key: &str| finite(&p[key], f64::MIN, f64::MAX);
    let (Some(min), Some(max)) = (value("min"), value("max")) else {
        return Err("pressure".into());
    };
    ensure(
        keys(p, &["min", "max"])
            && min <= max
            && ranges.is_none_or(|ranges| {
                ranges
                    .iter()
                    .any(|&(lo, hi)| min as f32 == lo && max as f32 == hi)
            }),
        "pressure",
    )
}

/// What the inks of a capture add up to, sample after sample.
#[derive(Default)]
struct InkTotals {
    /// The pressure range while writing (`Capture::pressure`).
    pressure: Option<(f32, f32)>,
    /// `Capture::pen_as_mouse`.
    pen_as_mouse: usize,
}

/// Parse one InkML document and check its annotations, stroke count and
/// the sample's optional pressure range, and its context timestamp
/// against the sample's `startedAt`.
fn ink(
    files: &BTreeMap<String, Vec<u8>>,
    file: &str,
    annotations: &[(&str, &str)],
    sample: &Value,
    started: Option<&str>,
    strokes: usize,
    totals: &mut InkTotals,
) -> Check<usize> {
    let doc = inkcommons_inkml::read(text(files, file)?).map_err(|e| format!("{file}: {e}"))?;
    // The T channel counts from the timestamp; it equals the manifest's
    // startedAt and is there only with it (docs/spec/inkml-profile.md).
    capture_times::inkml(text(files, file)?, started).map_err(|e| format!("{file}: {e}"))?;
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
    let with_lifts = doc
        .ink
        .strokes
        .iter()
        .flat_map(|s| &s.points)
        .filter_map(|p| p.pressure)
        .filter(|f| f.is_finite())
        .fold(None, |range: Option<(f32, f32)>, f| {
            Some(range.map_or((f, f), |(lo, hi)| (lo.min(f), hi.max(f))))
        });
    let writing = doc.ink.pressure_range();
    sample_pressure(
        sample,
        Some([
            writing.unwrap_or((0.0, 0.0)),
            with_lifts.unwrap_or((0.0, 0.0)),
        ]),
    )
    .map_err(|e| format!("{file}: {e}"))?;
    // The range while writing, without lift points (pressure 0). A sample with
    // no pressure at all (0, 0) does not lower another sample's range.
    if let Some((lo, hi)) = writing {
        totals.pressure = Some(match totals.pressure {
            None => (lo, hi),
            Some((0.0, 0.0)) => (lo, hi),
            Some(range) if (lo, hi) == (0.0, 0.0) => range,
            Some((a, b)) => (a.min(lo), b.max(hi)),
        });
    }
    totals.pen_as_mouse += doc
        .ink
        .strokes
        .iter()
        .zip(sample["pointerTypes"].as_array().into_iter().flatten())
        .filter(|(stroke, t)| *t == "mouse" && pen_pressure(stroke))
        .count();
    Ok(doc.ink.strokes.len())
}

/// Whether a stroke's pressure comes from a pen. Per the Pointer Events spec a
/// mouse reports 0.5 while a button is down and 0 otherwise, so any other
/// value comes from a pressure sensor, even when the browser says `mouse`
/// (some pen tablet drivers send mouse events with the pen's pressure).
pub fn pen_pressure(stroke: &inkcommons_recognizer::Stroke) -> bool {
    stroke
        .points
        .iter()
        .filter_map(|p| p.pressure)
        .any(|f| f.is_finite() && f > 0.0 && f != 0.5)
}

/// The optional reading after adapting the model to the writer: a reading by
/// the same model and reading type as `reading`, with `adapter`, the SHA-256
/// of the personal adapter file, the same for every sample, and `split`,
/// "train" or "heldout". The adapter file itself never comes in a ZIP.
fn adapted_reading(v: &Value, base: &Value, adapter: &mut Option<String>) -> Check<()> {
    let object = v.as_object().ok_or("adapted reading")?;
    let hash = v["adapter"]
        .as_str()
        .filter(|h| lower_hex_64(h))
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
    let decoding_ok = v["decoding"].as_object().is_some_and(settings);
    ensure(
        keys(
            v,
            &["text", "errors", "cer", "model", "outputType", "decoding"],
        ) && v["text"].as_str().is_some_and(|t| {
            t.chars().count() <= 256
                && !t
                    .chars()
                    .any(|c| c <= '\u{1f}' || matches!(c, '\u{fffe}' | '\u{ffff}'))
        }) && errors.is_some()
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

/// Decoding settings as recorded by the page (`settingsFor` in
/// collection.mjs): at most 16 entries named like identifiers, each null, a
/// boolean, a number, a short string or a short list of short strings.
fn settings(d: &Map<String, Value>) -> bool {
    let name = |k: &str| {
        let mut b = k.bytes();
        k.len() <= 32
            && b.next().is_some_and(|c| c.is_ascii_alphabetic())
            && b.all(|c| c.is_ascii_alphanumeric())
    };
    let short = |v: &Value, max: usize| v.as_str().is_some_and(|t| t.encode_utf16().count() <= max);
    d.len() <= 16
        && d.iter().all(|(k, v)| {
            name(k)
                && (v.is_null()
                    || v.is_boolean()
                    || finite(v, -1e9, 1e9).is_some()
                    || short(v, 64)
                    || v.as_array()
                        .is_some_and(|a| a.len() <= 8 && a.iter().all(|x| short(x, 16))))
        })
}

/// The optional draw of a run from the text prompt pools: pool name,
/// version, SHA-256, category, seed and the drawn prompt ids (`drawFor`).
fn draw(v: &Value) -> Check<()> {
    let pool = v["pool"].as_str().unwrap_or_default();
    let ids = v["ids"].as_array();
    let count = v["count"].as_u64();
    ensure(
        keys(
            v,
            &[
                "pool", "version", "sha256", "category", "seed", "count", "ids",
            ],
        ) && (1..=64).contains(&pool.len())
            && pool.as_bytes()[0].is_ascii_lowercase()
            && pool
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && v["version"].as_u64().is_some_and(|n| n >= 1)
            && v["sha256"].as_str().is_some_and(lower_hex_64)
            && (v["category"] == "mixed" || PROMPT_CATEGORIES.iter().any(|c| v["category"] == *c))
            && v["seed"].as_u64().is_some_and(|n| n <= u32::MAX as u64)
            && count.is_some_and(|n| (1..=1000).contains(&n))
            && ids.is_some_and(|ids| {
                ids.len() as u64 == count.unwrap_or(0)
                    && ids.iter().all(|id| id.as_str().is_some_and(prompt_id))
                    && ids
                        .iter()
                        .map(|id| id.as_str())
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        == ids.len()
            }),
        "draw",
    )
}

fn lower_hex_64(h: &str) -> bool {
    h.len() == 64 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A prompt id of the text pools: a lowercase letter and three digits.
fn prompt_id(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 4 && b[0].is_ascii_lowercase() && b[1..].iter().all(u8::is_ascii_digit)
}

/// The drawn prompt of a sample: `promptId`, `category` and `outputType`,
/// all or none, consistent with the draw and the reading (`drawnFor`).
/// Returns the category.
fn drawn(s: &Value, draw: Option<&Value>) -> Check<Option<String>> {
    let fields = ["promptId", "category", "outputType"];
    let present = fields.iter().filter(|k| s.get(**k).is_some()).count();
    if present == 0 {
        return Ok(None);
    }
    let category = s["category"].as_str().unwrap_or_default();
    ensure(
        present == 3
            && draw.is_some_and(|d| {
                d["ids"]
                    .as_array()
                    .is_some_and(|ids| ids.contains(&s["promptId"]))
                    && (d["category"] == "mixed" || d["category"] == category)
            })
            && PROMPT_CATEGORIES.contains(&category)
            && OUTPUT_TYPES.iter().any(|t| s["outputType"] == *t)
            && s.get("reading")
                .is_none_or(|r| r["outputType"] == s["outputType"]),
        "drawn prompt",
    )?;
    Ok(Some(category.into()))
}

/// Exact readings and CER per category, when every sample names its category.
fn categories(v: &Value, drawn: &[Option<String>]) -> Check<()> {
    let mut expected = BTreeMap::new();
    for category in drawn {
        let Some(category) = category else {
            return Err("run categories".into());
        };
        *expected.entry(category.as_str()).or_insert(0u64) += 1;
    }
    let object = v.as_object().ok_or("run categories")?;
    ensure(
        keys(v, &PROMPT_CATEGORIES)
            && object.len() == expected.len()
            && object.iter().all(|(category, c)| {
                let count = c["count"].as_u64();
                keys(c, &["count", "exact", "cer"])
                    && count.is_some()
                    && count == expected.get(category.as_str()).copied()
                    && c["exact"].as_u64().is_some_and(|e| Some(e) <= count)
                    && finite(&c["cer"], 0.0, f64::INFINITY).is_some()
            }),
        "run categories",
    )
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
        && {
            let n = |r: std::ops::Range<usize>| at[r].parse::<u32>().unwrap_or(99);
            (1..=12).contains(&n(5..7))
                && (1..=31).contains(&n(8..10))
                && n(11..13) < 24
                && n(14..16) < 60
                && n(17..19) < 60
        }
}

fn run(v: &Value, samples: &[Sample], drawn: &[Option<String>]) -> Check<Run> {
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
                "categories",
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
    if let Some(c) = v.get("categories") {
        categories(c, drawn)?;
    }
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
                "draw",
                "units",
                "samples",
                "contributor",
                "licence",
                "publishable",
                "run",
                "writer",
            ],
        ),
        "manifest fields",
    )?;
    ensure(
        match version {
            1 => [
                "contributor",
                "licence",
                "publishable",
                "input",
                "draw",
                "run",
                "writer",
            ]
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
    let writer = writer_profile::of_manifest(m)?;
    if let Some(d) = m.get("draw") {
        draw(d)?;
    }
    let entries = m["samples"].as_array().ok_or("samples")?;
    ensure(
        !entries.is_empty() && entries.len() + 2 == files.len(),
        "sample count does not match the files",
    )?;
    ensure(
        m.get("draw")
            .is_none_or(|d| entries.len() as u64 <= d["count"].as_u64().unwrap_or(0)),
        "drawn prompts",
    )?;
    ensure(
        files.keys().all(|f| {
            !f.starts_with("formula-") && !f.starts_with("lines-") && !f.starts_with("line-")
        }),
        "maths or multi-line files in a words ZIP",
    )?;
    let refs: Vec<&str> = text(files, "refs.tsv")?.split('\n').collect();
    ensure(
        refs.len() == entries.len() + 1 && refs.last() == Some(&""),
        "refs.tsv lines",
    )?;
    let mut totals = InkTotals::default();
    let mut adapter = None;
    let mut samples = Vec::new();
    let mut categories = Vec::new();
    let mut prompt_ids = std::collections::BTreeSet::new();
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
                    "pressure",
                    "guides",
                    "promptId",
                    "category",
                    "outputType",
                    "reading",
                    "adaptedReading",
                    "lang",
                    "startedAt",
                    "endedAt",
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
        // The page language, optional: the text keeps the decimal comma or
        // point it was written with.
        decimals::lang(s).map_err(|e| format!("{id}: {e}"))?;
        // When it was written, UTC, optional (both or neither).
        let times = capture_times::sample(s).map_err(|e| format!("{id}: {e}"))?;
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
            s,
            times.as_ref().map(|t| t.0.as_str()),
            pointers,
            &mut totals,
        )?;
        let reading = match s.get("reading") {
            Some(r) => Some(reading(r).map_err(|e| format!("{id}: {e}"))?),
            None => None,
        };
        if let Some(a) = s.get("adaptedReading") {
            adapted_reading(a, &s["reading"], &mut adapter).map_err(|e| format!("{id}: {e}"))?;
        }
        let category = drawn(s, m.get("draw")).map_err(|e| format!("{id}: {e}"))?;
        ensure(
            s.get("promptId")
                .is_none_or(|p| prompt_ids.insert(p.to_string())),
            &format!("{id}: drawn prompt repeated"),
        )?;
        categories.push(category);
        samples.push(Sample {
            id,
            prompt: prompt.into(),
            text: truth.into(),
            confirmed: true,
            strokes,
            reading,
            split: None,
        });
    }
    let run = match m.get("run") {
        Some(r) => Some(run(r, &samples, &categories)?),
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
        pressure: totals.pressure,
        pen_as_mouse: totals.pen_as_mouse,
        split: None,
        writer,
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
                "writer",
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
    // The prompt list decides the split: lists 1 and 3 are test, list 2 dev
    // (valid), the Evaluate page's list (math-eval-v1) eval-extra.
    let prompts = &m["prompts"];
    let version = prompts["version"].as_u64().unwrap_or(0) as u32;
    let list_id = prompts["list"].as_str().unwrap_or_default();
    let split = math_prompts::split_in(list_id, version);
    ensure(
        keys(prompts, &["list", "version", "sha256"]) && split.is_some(),
        "prompt list name or version",
    )?;
    let source = math_prompts::source_in(list_id, version).expect("checked");
    let per_prompt = list_id == math_prompts::LIST_ID && version >= 4;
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
    let writer = writer_profile::of_manifest(m)?;
    let entries = m["samples"].as_array().ok_or("samples")?;
    ensure(
        !entries.is_empty() && entries.len() + 2 == files.len(),
        "sample count does not match the files",
    )?;
    ensure(
        files.keys().all(|f| {
            !f.starts_with("word-") && !f.starts_with("lines-") && !f.starts_with("line-")
        }),
        "word or multi-line files in a maths ZIP",
    )?;
    let refs: Vec<&str> = text(files, "refs.tsv")?.lines().collect();
    ensure(refs.len() == entries.len(), "refs.tsv lines")?;
    let list = math_prompts::list_in(list_id, version).expect("checked");
    let mut totals = InkTotals::default();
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
                    "pressure",
                    "guides",
                    "reading",
                    "lang",
                    "model_shown",
                    "startedAt",
                    "endedAt",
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
        // The prompt form or its French display form, as the optional page
        // language requires (docs/data/math-capture.md). Never rewritten.
        let lang = decimals::lang(s).map_err(|e| format!("{id}: {e}"))?;
        decimals::model_shown(s).map_err(|e| format!("{id}: {e}"))?;
        // When it was written, UTC, optional (both or neither).
        let times = capture_times::sample(s).map_err(|e| format!("{id}: {e}"))?;
        decimals::check_math_latex(latex, &expected.canonical, lang)
            .map_err(|e| format!("{id}: {e}"))?;
        ensure(
            refs[i] == format!("{id}\t{prompt}\t{latex}"),
            &format!("{id}: refs.tsv"),
        )?;
        let pointers = pointer_types(s).map_err(|e| format!("{id}: {e}"))?;
        guides(s).map_err(|e| format!("{id}: {e}"))?;
        // Optional: what the maths model read (Evaluate page), checked
        // against the formula's own tokens.
        let reading = match s.get("reading") {
            Some(r) => Some(math_reading::check(r, latex).map_err(|e| format!("{id}: {e}"))?),
            None => None,
        };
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
                s,
                times.as_ref().map(|t| t.0.as_str()),
                pointers,
                &mut totals,
            )?
        } else {
            sample_pressure(s, None).map_err(|e| format!("{id}: {e}"))?;
            pointers
        };
        samples.push(Sample {
            id,
            prompt: prompt.into(),
            text: latex.into(),
            confirmed,
            strokes,
            reading,
            // List 4: the prompt's own split (`valid` or `test`).
            split: per_prompt.then_some(expected.split),
        });
    }
    // List 4: test when any sample is on a test prompt, else dev, as for
    // multi-line captures.
    let split = if per_prompt {
        Some(if samples.iter().any(|s| s.split == Some("test")) {
            "test"
        } else {
            "valid"
        })
    } else {
        split
    };
    Ok(Capture {
        kind: Kind::Math,
        manifest_version: 1,
        list: math_prompts::name_in(list_id, version).expect("checked"),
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
        pressure: totals.pressure,
        pen_as_mouse: totals.pen_as_mouse,
        split,
        writer,
    })
}

/// The multi-line capture (`docs/data/multiline-capture.md`): texts from the
/// multi-line prompt list, written over several lines. Each sample's prompt
/// decides its split (`dev` prompts `valid`, `test` prompts `test`); the
/// capture's `split` is `test` when any sample is on a test prompt.
fn multiline(files: &BTreeMap<String, Vec<u8>>, m: &Map<String, Value>) -> Check<Capture> {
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
                "writer",
                "confirmation",
                "samples",
            ],
        ) && m["version"] == 1
            && m["confirmation"] == "sample",
        "multi-line manifest version or fields",
    )?;
    let language = m["language"]
        .as_str()
        .filter(|l| multiline_prompts::LANGUAGES.contains(l))
        .ok_or("language")?;
    let device = m
        .get("device")
        .and_then(Value::as_str)
        .filter(|d| matches!(*d, "unspecified" | "computer" | "phone" | "tablet"))
        .ok_or("device")?;
    let list = multiline_prompts::repository();
    let prompts = &m["prompts"];
    ensure(
        keys(prompts, &["list", "version", "sha256"])
            && prompts["list"] == multiline_prompts::LIST_ID
            && prompts["version"] == list.version,
        "prompt list name or version",
    )?;
    let digest = format!("{:x}", Sha256::digest(multiline_prompts::LIST));
    ensure(
        prompts["sha256"] == digest.as_str(),
        "prompt list sha256 differs from this repository's list",
    )?;
    units(m)?;
    ensure(has(m, "contributor"), "contributor")?;
    let (credit, name, evaluation, training) = contributor(m)?;
    let licence = licence(m, evaluation, true)?;
    let (input, guessed) = input(m)?;
    let writer = writer_profile::of_manifest(m)?;
    let entries = m["samples"].as_array().ok_or("samples")?;
    ensure(
        !entries.is_empty() && entries.len() + 2 == files.len(),
        "sample count does not match the files",
    )?;
    ensure(
        files.keys().all(|f| {
            !f.starts_with("word-") && !f.starts_with("formula-") && !f.starts_with("line-")
        }),
        "word, maths or line files in a multi-line ZIP",
    )?;
    let refs: Vec<&str> = text(files, "refs.tsv")?.lines().collect();
    ensure(refs.len() == entries.len(), "refs.tsv lines")?;
    let mut totals = InkTotals::default();
    let mut samples = Vec::new();
    for (i, s) in entries.iter().enumerate() {
        let id = format!("lines-{:04}", i + 1);
        let file = format!("{id}.inkml");
        ensure(
            keys(
                s,
                &[
                    "id",
                    "file",
                    "prompt",
                    "text",
                    "lines",
                    "lang",
                    "confirmed",
                    "pointerTypes",
                    "pressure",
                    "guides",
                    "strokeLines",
                    "reading",
                    "startedAt",
                    "endedAt",
                ],
            ) && s["id"] == id.as_str()
                && s["file"] == file.as_str()
                && s["confirmed"].is_boolean(),
            &format!("sample {}", i + 1),
        )?;
        let prompt_id = s["prompt"]
            .as_str()
            .ok_or_else(|| format!("{id}: prompt"))?;
        let prompt = list
            .get(prompt_id)
            .ok_or_else(|| format!("{id}: prompt {prompt_id:?} is not in the list"))?;
        let truth = prompt.truth();
        ensure(
            prompt.language == language && s["lang"] == language,
            &format!("{id}: lang differs from the session or prompt language"),
        )?;
        ensure(
            s["text"] == truth.as_str(),
            &format!("{id}: text differs from the prompt"),
        )?;
        ensure(
            s.get("lines")
                .is_some_and(|n| *n == json!(prompt.expected_lines())),
            &format!("{id}: lines differs from the prompt's line count"),
        )?;
        ensure(
            refs[i] == format!("{id}\t{prompt_id}\t{}", multiline_prompts::escape(&truth)),
            &format!("{id}: refs.tsv"),
        )?;
        let pointers = pointer_types(s).map_err(|e| format!("{id}: {e}"))?;
        guides(s).map_err(|e| format!("{id}: {e}"))?;
        // Optional: what the Evaluate page read, rescored here (CER with
        // line breaks), never trusted.
        let reading = match s.get("reading") {
            Some(r) => {
                let text = r["text"]
                    .as_str()
                    .filter(|_| r["model"]["id"].is_string())
                    .ok_or_else(|| format!("{id}: reading"))?;
                let score = multiline_score::score(&truth, prompt.free, text);
                Some((score.with_breaks.errors as u64, score.with_breaks.rate()))
            }
            None => None,
        };
        // Optional writing times; ink() checks the InkML start timestamp of
        // a confirmed sample against startedAt.
        let times = capture_times::sample(s).map_err(|e| format!("{id}: {e}"))?;
        let confirmed = s["confirmed"] == true;
        let strokes = if confirmed {
            ink(
                files,
                &file,
                &[
                    ("truth", &truth),
                    ("source", "inkcommons-multiline-capture"),
                    ("language", language),
                    ("prompt", prompt_id),
                ],
                s,
                times.as_ref().map(|t| t.0.as_str()),
                pointers,
                &mut totals,
            )?
        } else {
            sample_pressure(s, None).map_err(|e| format!("{id}: {e}"))?;
            pointers
        };
        if let Some(lines) = s.get("strokeLines") {
            multiline_prompts::stroke_lines(lines, truth.split('\n').count(), strokes)
                .map_err(|e| format!("{id}: {e}"))?;
        }
        samples.push(Sample {
            id,
            prompt: prompt_id.into(),
            text: truth,
            confirmed,
            strokes,
            reading,
            split: Some(if prompt.split == "test" {
                "test"
            } else {
                "valid"
            }),
        });
    }
    let split = if samples.iter().any(|s| s.split == Some("test")) {
        "test"
    } else {
        "valid"
    };
    Ok(Capture {
        kind: Kind::Multiline,
        manifest_version: 1,
        list: format!("multiline-v{}", list.version),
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
        run: None,
        pressure: totals.pressure,
        pen_as_mouse: totals.pen_as_mouse,
        split: Some(split),
        writer,
    })
}

/// The held-out line capture (`docs/data/line-heldout-capture.md`): one line
/// per sample from the held-out line list, all prompts of one split. The
/// capture's `split` is `valid` for dev prompts and `test` for test prompts.
fn line(files: &BTreeMap<String, Vec<u8>>, m: &Map<String, Value>) -> Check<Capture> {
    let manifest = Value::Object(m.clone());
    ensure(
        keys(
            &manifest,
            &[
                "version",
                "kind",
                "prompts",
                "split",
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
            ],
        ) && m["version"] == 1
            && m["confirmation"] == "sample",
        "held-out line manifest version or fields",
    )?;
    let language = m["language"]
        .as_str()
        .filter(|l| *l == line_prompts::LANGUAGE)
        .ok_or("language")?;
    let split = m["split"]
        .as_str()
        .filter(|s| line_prompts::SPLITS.contains(s))
        .ok_or("split")?;
    let device = m
        .get("device")
        .and_then(Value::as_str)
        .filter(|d| matches!(*d, "unspecified" | "computer" | "phone" | "tablet"))
        .ok_or("device")?;
    let list = line_prompts::repository();
    let prompts = &m["prompts"];
    ensure(
        keys(prompts, &["list", "version", "sha256"])
            && prompts["list"] == line_prompts::LIST_ID
            && prompts["version"] == list.version,
        "prompt list name or version",
    )?;
    let digest = format!("{:x}", Sha256::digest(line_prompts::LIST));
    ensure(
        prompts["sha256"] == digest.as_str(),
        "prompt list sha256 differs from this repository's list",
    )?;
    units(m)?;
    ensure(has(m, "contributor"), "contributor")?;
    let (credit, name, evaluation, training) = contributor(m)?;
    let licence = licence(m, evaluation, true)?;
    let (input, guessed) = input(m)?;
    let writer = writer_profile::of_manifest(m)?;
    let entries = m["samples"].as_array().ok_or("samples")?;
    ensure(
        !entries.is_empty() && entries.len() + 2 == files.len(),
        "sample count does not match the files",
    )?;
    ensure(
        files.keys().all(|f| {
            f == "manifest.json"
                || f == "refs.tsv"
                || (f.starts_with("line-") && f.ends_with(".inkml"))
        }),
        "unexpected files in a held-out line ZIP",
    )?;
    let refs: Vec<&str> = text(files, "refs.tsv")?.lines().collect();
    ensure(refs.len() == entries.len(), "refs.tsv lines")?;
    let mut totals = InkTotals::default();
    let mut samples = Vec::new();
    for (i, s) in entries.iter().enumerate() {
        let id = format!("line-{:04}", i + 1);
        let file = format!("{id}.inkml");
        ensure(
            keys(
                s,
                &[
                    "id",
                    "file",
                    "prompt",
                    "text",
                    "category",
                    "outputType",
                    "lang",
                    "confirmed",
                    "pointerTypes",
                    "pressure",
                    "guides",
                    "startedAt",
                    "endedAt",
                ],
            ) && s["id"] == id.as_str()
                && s["file"] == file.as_str()
                && s["confirmed"].is_boolean(),
            &format!("sample {}", i + 1),
        )?;
        let prompt_id = s["prompt"]
            .as_str()
            .ok_or_else(|| format!("{id}: prompt"))?;
        let prompt = list
            .get(prompt_id)
            .ok_or_else(|| format!("{id}: prompt {prompt_id:?} is not in the list"))?;
        ensure(
            prompt.split == split,
            &format!("{id}: prompt {prompt_id} is not a {split} prompt"),
        )?;
        ensure(
            s["lang"] == language,
            &format!("{id}: lang differs from the session language"),
        )?;
        ensure(
            s["text"] == prompt.text.as_str()
                && s["category"] == prompt.category.as_str()
                && s["outputType"] == prompt.output_type.name(),
            &format!("{id}: text, category or outputType differs from the prompt"),
        )?;
        ensure(
            refs[i] == format!("{id}\t{prompt_id}\t{}", prompt.text),
            &format!("{id}: refs.tsv"),
        )?;
        let pointers = pointer_types(s).map_err(|e| format!("{id}: {e}"))?;
        guides(s).map_err(|e| format!("{id}: {e}"))?;
        let times = capture_times::sample(s).map_err(|e| format!("{id}: {e}"))?;
        let confirmed = s["confirmed"] == true;
        let strokes = if confirmed {
            ink(
                files,
                &file,
                &[
                    ("truth", &prompt.text),
                    ("source", "inkcommons-line-heldout-capture"),
                    ("language", language),
                    ("prompt", prompt_id),
                ],
                s,
                times.as_ref().map(|t| t.0.as_str()),
                pointers,
                &mut totals,
            )?
        } else {
            sample_pressure(s, None).map_err(|e| format!("{id}: {e}"))?;
            pointers
        };
        samples.push(Sample {
            id,
            prompt: prompt_id.into(),
            text: prompt.text.clone(),
            confirmed,
            strokes,
            reading: None,
            split: Some(if split == "test" { "test" } else { "valid" }),
        });
    }
    Ok(Capture {
        kind: Kind::Line,
        manifest_version: 1,
        list: format!("line-heldout-v{}", list.version),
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
        run: None,
        pressure: totals.pressure,
        pen_as_mouse: totals.pen_as_mouse,
        split: Some(if split == "test" { "test" } else { "valid" }),
        writer,
    })
}

/// Check a capture read from a ZIP.
pub fn parse(files: &BTreeMap<String, Vec<u8>>) -> Check<Capture> {
    let manifest: Value = serde_json::from_str(text(files, "manifest.json")?)
        .map_err(|e| format!("manifest.json: {e}"))?;
    let m = manifest.as_object().ok_or("manifest is not an object")?;
    if inkcommons_eval::session_capture::is_session(&manifest) {
        return Err("a session capture: its runs are read one by one".into());
    }
    files.get("refs.tsv").ok_or("refs.tsv missing")?;
    if m.get("kind").is_some() {
        match m["kind"].as_str() {
            Some("math") => math(files, m),
            Some("multiline") => multiline(files, m),
            Some("line") => line(files, m),
            _ => Err("unknown capture kind".into()),
        }
    } else {
        words(files, m)
    }
}
