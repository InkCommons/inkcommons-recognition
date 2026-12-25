//! Light, local analysis of a filed capture: the current models read every
//! sample, and each reading is scored against the confirmed reference.
//!
//! - Words captures: the line models (M2.9, M2.10 by default) with the
//!   decoder settings of the site (`crates/wasm/src/lib.rs`): per sample
//!   output type, the language's character LM for `auto` and `text`, the
//!   maths LM for `inline-math` and `alphanumeric`, marks in stroke order,
//!   four candidates.
//! - Maths captures: the maths stroke model (M8.11), up to five candidates,
//!   on confirmed formulas only. Scored on canonical LaTeX tokens. A braced
//!   system of equations reads as one `\begin{cases}…\end{cases}`
//!   candidate (ADR 0052).
//!
//! The analysis runs in its own process (`inkinbox analyse ID`), started by
//! the page at nice 19, with at most two threads. It writes
//! `captures/<id>/analysis/status.json` while it runs and `results.json` at
//! the end, both mode 600 in a mode 700 folder. Nothing leaves the machine.
use crate::capture::Kind;
use crate::ingest::Context;
use crate::models::{self, Family, Verified};
use crate::store::{self, Loaded};
use crate::util;
use inkcommons_recognizer::decode::{BeamOptions, LanguageModel, Lexicon, OutputType, SymbolLm};
use inkcommons_recognizer::lines::{line_ink, segment_lines};
use inkcommons_recognizer::math_parse::{recognize_n_rescored, Rescoring};
use inkcommons_recognizer::math_prior::LatexPrior;
use inkcommons_recognizer::metrics::{edit_distance, normalize};
use inkcommons_recognizer::page::{read_system, ModelReader, SystemReader};
use inkcommons_recognizer::symbol_mlp::{StrokeModel, SymbolMlp};
use inkcommons_recognizer::{Augment, CtcRecognizer, Ink, Model, Options};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

pub const RESULTS_VERSION: u64 = 1;
/// Candidates kept per reading.
const LINE_CANDIDATES: usize = 4;
const MATH_CANDIDATES: usize = 5;

/// Analysis settings, from `[analysis]` in the configuration.
#[derive(Clone, Debug)]
pub struct Settings {
    pub model_cache: Option<PathBuf>,
    /// Worker threads, 1 or 2.
    pub threads: usize,
    pub line_models: Vec<String>,
    pub math_model: String,
    /// LaTeX token prior (M8.11c): maths captures are then read twice,
    /// without and with n-best rescoring at `math_prior_weight`.
    pub math_prior: Option<String>,
    pub math_prior_weight: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            model_cache: None,
            threads: 2,
            line_models: vec!["m2.9-preview".into(), "m2.10-preview".into()],
            math_model: "m8.11d-math-preview".into(),
            math_prior: Some("m8.11c-math-prior".into()),
            math_prior_weight: 0.25,
        }
    }
}

impl Settings {
    /// Bundles used for a kind of capture.
    pub fn tags(&self, kind: Kind) -> Vec<String> {
        match kind {
            Kind::Words | Kind::Multiline | Kind::Line => self.line_models.clone(),
            Kind::Math => std::iter::once(self.math_model.clone())
                .chain(self.math_prior.clone())
                .collect(),
        }
    }

    /// Label of the rescored maths reading.
    pub fn prior_label(&self) -> Option<String> {
        self.math_prior
            .as_ref()
            .map(|_| format!("{}+prior-{}", self.math_model, self.math_prior_weight))
    }

    /// Readings made for a kind of capture: one per line model, or the maths
    /// model without and (with a prior) with rescoring.
    pub fn labels(&self, kind: Kind) -> Vec<String> {
        match kind {
            Kind::Words | Kind::Multiline | Kind::Line => self.line_models.clone(),
            Kind::Math => std::iter::once(self.math_model.clone())
                .chain(self.prior_label())
                .collect(),
        }
    }

    /// Verify every bundle needed for a kind of capture.
    pub fn bundles(&self, kind: Kind) -> Result<Vec<Verified>, String> {
        let cache = self
            .model_cache
            .as_deref()
            .ok_or("set [analysis] model_cache in the configuration")?;
        self.tags(kind)
            .iter()
            .map(|t| {
                let v = models::verify(cache, t)?;
                let fits = match kind {
                    Kind::Words | Kind::Multiline | Kind::Line => v.family == Family::Line,
                    Kind::Math => matches!(v.family, Family::Math | Family::Prior),
                };
                if !fits {
                    return Err(format!("{t} is not a {} model", kind.as_str()));
                }
                Ok(v)
            })
            .collect()
    }
}

/// The analysis folder of a capture (`Loaded::analysis_dir`).
pub fn dir(analysis_dir: &Path) -> PathBuf {
    analysis_dir.to_path_buf()
}

fn status_path(capture_dir: &Path) -> PathBuf {
    dir(capture_dir).join("status.json")
}

fn results_path(capture_dir: &Path) -> PathBuf {
    dir(capture_dir).join("results.json")
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn alive(pid: u64) -> bool {
    pid > 0 && Path::new(&format!("/proc/{pid}")).exists()
}

/// The job's status: `none`, `queued`, `running`, `done` or `failed`. A
/// running job whose process is gone is reported as failed.
pub fn status(capture_dir: &Path) -> Value {
    let Some(mut s) = read_json(&status_path(capture_dir)) else {
        return json!({"state": "none"});
    };
    if matches!(s["state"].as_str(), Some("running" | "queued"))
        && !alive(s["pid"].as_u64().unwrap_or(0))
    {
        s["state"] = json!("failed");
        s["error"] = json!("the analysis process stopped");
    }
    if let Some(o) = s.as_object_mut() {
        o.remove("pid");
    }
    s
}

/// Cached results, if any.
pub fn results(capture_dir: &Path) -> Option<Value> {
    read_json(&results_path(capture_dir))
}

fn write_status(capture_dir: &Path, value: &Value) -> Result<(), String> {
    util::replace(&status_path(capture_dir), value.to_string().as_bytes())
        .map_err(|e| e.to_string())
}

/// Start the analysis process for a capture. `command` is the program and
/// its leading arguments; the capture id is appended. Refuses a second job
/// on the same capture while one runs.
pub fn start(capture_dir: &Path, id: &str, command: &[String]) -> Result<Child, String> {
    let (program, args) = command.split_first().ok_or("analysis is not set up")?;
    let d = dir(capture_dir);
    util::private_dir(&d).map_err(|e| e.to_string())?;
    let current = status(capture_dir);
    if matches!(current["state"].as_str(), Some("running" | "queued")) {
        return Err("an analysis of this capture is already running".into());
    }
    let log = d.join("job.log");
    let _ = fs::remove_file(&log);
    let out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&log)
        .map_err(|e| e.to_string())?;
    util::chmod(&log, 0o600).map_err(|e| e.to_string())?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    let (_, at) = util::now();
    let child = Command::new(program)
        .args(args)
        .arg(id)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
        .map_err(|e| format!("cannot start the analysis: {e}"))?;
    write_status(
        capture_dir,
        &json!({"state": "queued", "pid": child.id(), "started": at, "done": 0, "total": 0}),
    )?;
    Ok(child)
}

// ---------------------------------------------------------------------------
// Scoring and error categories.

fn base(c: char) -> String {
    c.to_string()
        .nfd()
        .filter(|m| !is_combining_mark(*m))
        .collect()
}

fn has_mark(c: char) -> bool {
    c.to_string().nfd().any(is_combining_mark)
}

/// Category of a substitution of reference `r` by `h`.
fn substitution(r: char, h: char) -> &'static str {
    if base(r) == base(h) {
        if has_mark(r) && !has_mark(h) {
            "accent_lost"
        } else if !has_mark(r) && has_mark(h) {
            "accent_added"
        } else {
            "accent_wrong"
        }
    } else if r.to_lowercase().eq(h.to_lowercase()) {
        "case"
    } else if base(r).to_lowercase() == base(h).to_lowercase() {
        "case_and_accent"
    } else if r.is_ascii_digit() || h.is_ascii_digit() {
        "digit"
    } else if r.is_alphabetic() && h.is_alphabetic() {
        "letter"
    } else if r.is_whitespace() || h.is_whitespace() {
        "space"
    } else {
        "symbol"
    }
}

fn class(c: char) -> &'static str {
    if c.is_whitespace() {
        "space"
    } else if c.is_ascii_digit() {
        "digit"
    } else if c.is_alphabetic() {
        "letter"
    } else {
        "symbol"
    }
}

/// Character alignment of a reading with its reference: segments of the
/// reading for the page, and counts by error category.
pub fn align(reference: &str, hypothesis: &str) -> (Vec<Value>, BTreeMap<String, u64>) {
    let r: Vec<char> = normalize(reference).chars().collect();
    let h: Vec<char> = normalize(hypothesis).chars().collect();
    let (n, m) = (r.len(), h.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let sub = d[i - 1][j - 1] + usize::from(r[i - 1] != h[j - 1]);
            d[i][j] = sub.min(d[i - 1][j] + 1).min(d[i][j - 1] + 1);
        }
    }
    let mut ops = Vec::new();
    let (mut i, mut j) = (n, m);
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && d[i][j] == d[i - 1][j - 1] + usize::from(r[i - 1] != h[j - 1]) {
            ops.push(if r[i - 1] == h[j - 1] {
                ('=', Some(r[i - 1]), Some(h[j - 1]))
            } else {
                ('s', Some(r[i - 1]), Some(h[j - 1]))
            });
            i -= 1;
            j -= 1;
        } else if i > 0 && d[i][j] == d[i - 1][j] + 1 {
            ops.push(('d', Some(r[i - 1]), None));
            i -= 1;
        } else {
            ops.push(('i', None, Some(h[j - 1])));
            j -= 1;
        }
    }
    ops.reverse();
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut segments: Vec<Value> = Vec::new();
    for (op, rc, hc) in ops {
        let category = match (op, rc, hc) {
            ('s', Some(a), Some(b)) => Some(substitution(a, b).to_string()),
            ('d', Some(a), _) => Some(format!("missing_{}", class(a))),
            ('i', _, Some(b)) => Some(format!("extra_{}", class(b))),
            _ => None,
        };
        if let Some(c) = &category {
            *counts.entry(c.clone()).or_default() += 1;
        }
        // Merge runs of correct characters.
        if op == '=' {
            if let Some(last) = segments.last_mut().filter(|s| s["op"] == "=") {
                let text = format!("{}{}", last["h"].as_str().unwrap_or(""), hc.unwrap());
                last["h"] = json!(text);
                last["r"] = json!(text);
                continue;
            }
        }
        segments.push(json!({
            "op": op.to_string(),
            "r": rc.map(String::from),
            "h": hc.map(String::from),
            "category": category,
        }));
    }
    (segments, counts)
}

/// LaTeX tokens: control words, single-character commands and characters,
/// without spaces.
pub fn latex_tokens(latex: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = latex.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        if c == '\\' {
            let mut t = String::from('\\');
            while let Some(&n) = chars.peek().filter(|n| n.is_ascii_alphabetic()) {
                t.push(n);
                chars.next();
            }
            if t.len() == 1 {
                if let Some(n) = chars.next() {
                    t.push(n);
                }
            }
            out.push(t);
        } else {
            out.push(c.to_string());
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Readers.

struct Line {
    tag: String,
    model: CtcRecognizer,
    lms: BTreeMap<&'static str, LanguageModel>,
    math_lm: LanguageModel,
    /// Open word lexicons (`lm/{fr,en}.lex`), only for the M2.10 decoding arms.
    lexicons: BTreeMap<&'static str, Lexicon>,
}

/// The M2.10 decoding arms (eval/thresholds/m2.10-real.toml, [decoding]),
/// with the semantics of `inkrec batch --open-lexicon DIR 5` and `--tta default`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Decoding {
    Plain,
    Lexicon,
    Tta,
    LexiconTta,
}

impl Decoding {
    const ALL: [Self; 4] = [Self::Plain, Self::Lexicon, Self::Tta, Self::LexiconTta];
    /// Unknown-word penalty of the open lexicon arms.
    const PENALTY: f32 = 5.0;
    /// Variants decoded at once by the TTA arms (`--tta-pool` default).
    const POOL: usize = 4;

    fn name(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Lexicon => "lexicon",
            Self::Tta => "tta",
            Self::LexiconTta => "lexicon_tta",
        }
    }

    fn lexicon(self) -> bool {
        matches!(self, Self::Lexicon | Self::LexiconTta)
    }

    fn tta(self) -> bool {
        matches!(self, Self::Tta | Self::LexiconTta)
    }
}

fn read_file(v: &Verified, file: &str) -> Result<Vec<u8>, String> {
    fs::read(v.path(file)).map_err(|e| format!("{}/{file}: {e}", v.tag))
}

impl Line {
    fn load(v: &Verified) -> Result<Self, String> {
        Self::from_files(v.tag, |f| read_file(v, f))
    }

    /// A line model from any files: `model.safetensors`, `model.alphabet.txt`
    /// and `lm/{fr-4,en-4,math-5}.lm`.
    fn from_files(
        tag: &str,
        read: impl Fn(&str) -> Result<Vec<u8>, String>,
    ) -> Result<Self, String> {
        let lm = |f: &str| -> Result<LanguageModel, String> {
            LanguageModel::from_bytes(&read(f)?).map_err(|e| format!("{tag}/{f}: {e}"))
        };
        Ok(Self {
            tag: tag.to_string(),
            model: CtcRecognizer::from_bytes(
                &read("model.safetensors")?,
                &read("model.alphabet.txt")?,
            )
            .map_err(|e| format!("{tag}: {e}"))?,
            lms: [("fr", lm("lm/fr-4.lm")?), ("en", lm("lm/en-4.lm")?)]
                .into_iter()
                .collect(),
            math_lm: lm("lm/math-5.lm")?,
            lexicons: BTreeMap::new(),
        })
    }

    /// Adds the open word lexicons `lm/{fr,en}.lex` for the decoding arms.
    fn with_lexicons(
        mut self,
        read: impl Fn(&str) -> Result<Vec<u8>, String>,
    ) -> Result<Self, String> {
        for lang in ["fr", "en"] {
            let f = format!("lm/{lang}.lex");
            let text =
                String::from_utf8(read(&f)?).map_err(|_| format!("{}/{f}: not UTF-8", self.tag))?;
            let lexicon =
                Lexicon::new(text.lines()).map_err(|e| format!("{}/{f}: {e}", self.tag))?;
            self.lexicons.insert(lang, lexicon);
        }
        Ok(self)
    }

    /// The site's decoder (crates/wasm/src/lib.rs, Engine::beam) with its defaults.
    fn read(&self, ink: &Ink, language: &str, output: OutputType) -> Result<Vec<Value>, String> {
        self.read_with(ink, language, output, Decoding::Plain)
    }

    /// [`Self::read`] with a decoding arm: the open lexicon only for text
    /// output with a word LM (plain decoding otherwise), TTA on every output.
    fn read_with(
        &self,
        ink: &Ink,
        language: &str,
        output: OutputType,
        decoding: Decoding,
    ) -> Result<Vec<Value>, String> {
        let lm = self.lms.get(language).filter(|_| output.uses_words());
        let math = matches!(output, OutputType::InlineMath | OutputType::Alphanumeric);
        let mut beam = if lm.is_some() {
            BeamOptions {
                width: 4,
                lm_order: 4,
                lm_weight: 0.35,
                word_bonus: 1.5,
                char_bonus: 1.0,
                ..Default::default()
            }
        } else if math {
            BeamOptions {
                lm_order: 5,
                lm_weight: 0.35,
                word_bonus: 0.0,
                char_bonus: 0.5,
                ..Default::default()
            }
        } else {
            BeamOptions::default()
        };
        beam.lm = lm;
        beam.output_type = output;
        if math {
            beam.symbol_lm = Some(SymbolLm {
                lm: &self.math_lm,
                order: beam.lm_order,
                weight: beam.lm_weight,
                word_bonus: beam.word_bonus,
                char_bonus: beam.char_bonus,
                numeric_class: false,
            });
        }
        if decoding.lexicon() && output == OutputType::Text && lm.is_some() {
            let lexicon = self
                .lexicons
                .get(language)
                .ok_or_else(|| format!("{}: no lm/{language}.lex", self.tag))?;
            beam.lexicon = Some(lexicon);
            beam.unknown_word_penalty = Some(Decoding::PENALTY);
        }
        beam.validate()?;
        let options = Options {
            languages: vec![if lm.is_some() { language } else { "fr" }.to_string()],
            max_candidates: LINE_CANDIDATES,
            output_type: output,
            ..Default::default()
        };
        let result = if decoding.tta() {
            self.model
                .recognize_augmented(ink, &options, beam, &Augment::DEFAULT, Decoding::POOL)
        } else {
            self.model.recognize_with_beam(ink, &options, beam)
        }
        .map_err(|e| format!("{}: {e:?}", self.tag))?;
        Ok(result
            .candidates
            .iter()
            .map(|c| json!({"text": c.text, "score": c.score}))
            .collect())
    }
}

struct MathReader {
    model: StrokeModel,
    id: Model,
}

impl MathReader {
    fn load(v: &Verified) -> Result<Self, String> {
        let mlp = |name: &str| -> Result<SymbolMlp, String> {
            SymbolMlp::from_bytes(
                &read_file(v, &format!("math/{name}.safetensors"))?,
                &read_file(v, &format!("math/{name}.alphabet.txt"))?,
            )
            .map_err(|e| format!("{}: {name}: {e:?}", v.tag))
        };
        Ok(Self {
            model: StrokeModel::new(mlp("pairs")?, mlp("context")?)
                .map_err(|e| format!("{}: {e:?}", v.tag))?,
            id: Model {
                id: "inkcommons-math-stroke-model".into(),
                version: v.tag.into(),
            },
        })
    }

    /// Read a formula, with n-best rescoring by `prior` if given (M8.11c).
    /// A braced system of equations gives its one system reading instead.
    fn read(&self, ink: &Ink, prior: Option<(&LatexPrior, f32)>) -> Result<Vec<Value>, String> {
        let strokes: Vec<u32> = (0..ink.strokes.len() as u32).collect();
        let rescoring = prior.map(|(prior, weight)| Rescoring { prior, weight });
        let reader = ModelReader {
            model: &self.model,
            id: &self.id,
            rescoring: rescoring.as_ref(),
        };
        if let Some(system) = system_reading(&reader, ink) {
            return Ok(vec![system]);
        }
        let result = recognize_n_rescored(
            &self.model,
            ink,
            &strokes,
            &self.id,
            MATH_CANDIDATES,
            rescoring.as_ref(),
        )
        .map_err(|e| format!("{e:?}"))?;
        Ok(result
            .candidates
            .iter()
            .map(|c| json!({"text": c.latex, "score": c.score}))
            .collect())
    }
}

/// The reading of a braced system of equations (ADR 0052), or `None` for
/// any other ink, which then keeps its usual n-best. One candidate: the
/// rows' best readings in a `cases` environment, scored by its weakest row.
pub fn system_reading(reader: &dyn SystemReader, ink: &Ink) -> Option<Value> {
    let system = read_system(reader, ink).ok().flatten()?;
    let score = system
        .rows
        .iter()
        .map(|row| row.candidate().score)
        .fold(f64::INFINITY, f64::min);
    Some(json!({"text": system.latex(), "score": score}))
}

enum Reader<'a> {
    Line(Box<Line>),
    Math(&'a MathReader, Option<(&'a LatexPrior, f32)>),
}

/// Score one reading (n-best, best first) against the reference.
pub fn score(kind: Kind, reference: &str, nbest: Vec<Value>) -> Value {
    let top = nbest
        .first()
        .and_then(|c| c["text"].as_str())
        .unwrap_or("")
        .to_string();
    let (errors, length, exact, in_nbest, segments, categories) = match kind {
        Kind::Words | Kind::Multiline | Kind::Line => {
            let r: Vec<char> = normalize(reference).chars().collect();
            let h: Vec<char> = normalize(&top).chars().collect();
            let (segments, categories) = align(reference, &top);
            let found = nbest
                .iter()
                .position(|c| normalize(c["text"].as_str().unwrap_or("")) == normalize(reference));
            (
                edit_distance(&r, &h),
                r.len(),
                r == h,
                found,
                segments,
                categories,
            )
        }
        Kind::Math => {
            let r = latex_tokens(reference);
            let h = latex_tokens(&top);
            let found = nbest
                .iter()
                .position(|c| latex_tokens(c["text"].as_str().unwrap_or("")) == r);
            let errors = edit_distance(&r, &h);
            let mut categories = BTreeMap::new();
            if errors > 0 {
                let (lr, lh) = (r.len(), h.len());
                let missing = lr.saturating_sub(lh) as u64;
                let extra = lh.saturating_sub(lr) as u64;
                let subs = errors as u64 - missing - extra;
                for (k, v) in [
                    ("token_missing", missing),
                    ("token_extra", extra),
                    ("token_wrong", subs),
                ] {
                    if v > 0 {
                        categories.insert(k.to_string(), v);
                    }
                }
            }
            (errors, r.len(), r == h, found, Vec::new(), categories)
        }
    };
    json!({
        "top": top,
        "nbest": nbest,
        "errors": errors,
        "length": length,
        "rate": if length == 0 { 0.0 } else { errors as f64 / length as f64 },
        "exact": exact,
        "in_nbest": in_nbest.map(|k| k + 1),
        "segments": segments,
        "categories": categories,
    })
}

/// The reading type of a sample: its own `outputType`, else the one its
/// stored reading used (older Evaluate ZIPs keep it in `reading.decoding`
/// only), else `auto`.
pub fn output_name(entry: Option<&Value>) -> &str {
    entry
        .and_then(|e| {
            [
                &e["outputType"],
                &e["reading"]["outputType"],
                &e["reading"]["decoding"]["outputType"],
            ]
            .into_iter()
            .find_map(|v| v.as_str().filter(|t| OutputType::from_name(t).is_some()))
        })
        .unwrap_or("auto")
}

fn output_type(entry: Option<&Value>) -> OutputType {
    OutputType::from_name(output_name(entry)).unwrap_or(OutputType::Auto)
}

/// Per model aggregates over scored samples.
pub fn aggregate(samples: &Map<String, Value>, tags: &[String]) -> Value {
    let mut out = Map::new();
    for tag in tags {
        let (mut n, mut exact, mut errors, mut length, mut found) = (0u64, 0u64, 0u64, 0u64, 0u64);
        let mut categories: BTreeMap<String, u64> = BTreeMap::new();
        let mut by_type: BTreeMap<String, (u64, u64, u64, u64)> = BTreeMap::new();
        // The diagnostic list: per category, writing-path step and vocabulary.
        let mut by_tag: [BTreeMap<String, (u64, u64, u64, u64)>; 3] = Default::default();
        let mut failed = 0u64;
        for s in samples.values() {
            let r = &s["models"][tag.as_str()];
            if r.is_null() {
                continue;
            }
            if r.get("error").is_some() {
                failed += 1;
                continue;
            }
            n += 1;
            let e = r["errors"].as_u64().unwrap_or(0);
            let l = r["length"].as_u64().unwrap_or(0);
            let x = u64::from(r["exact"] == true);
            exact += x;
            errors += e;
            length += l;
            found += u64::from(r["in_nbest"].is_u64());
            for (k, v) in r["categories"].as_object().into_iter().flatten() {
                *categories.entry(k.clone()).or_default() += v.as_u64().unwrap_or(0);
            }
            let t = by_type
                .entry(s["output_type"].as_str().unwrap_or("auto").to_string())
                .or_default();
            t.0 += 1;
            t.1 += x;
            t.2 += e;
            t.3 += l;
            for (map, key) in by_tag.iter_mut().zip(["category", "step", "vocabulary"]) {
                if !s[key].is_null() {
                    let name = s[key]
                        .as_str()
                        .map_or_else(|| s[key].to_string(), String::from);
                    let t = map.entry(name).or_default();
                    t.0 += 1;
                    t.1 += x;
                    t.2 += e;
                    t.3 += l;
                }
            }
        }
        let rate = |e: u64, l: u64| if l == 0 { 0.0 } else { e as f64 / l as f64 };
        let table = |m: &BTreeMap<String, (u64, u64, u64, u64)>| {
            m.iter()
                .map(|(k, (n, x, e, l))| {
                    (
                        k.clone(),
                        json!({"samples": n, "exact": x, "rate": rate(*e, *l)}),
                    )
                })
                .collect::<Map<_, _>>()
        };
        let mut value = json!({
                "samples": n, "failed": failed, "exact": exact, "errors": errors, "length": length,
                "rate": rate(errors, length), "in_nbest": found, "categories": categories,
                "by_output_type": table(&by_type),
        });
        if !by_tag[0].is_empty() {
            value["by_category"] = json!(table(&by_tag[0]));
            value["by_step"] = json!(table(&by_tag[1]));
            value["by_vocabulary"] = json!(table(&by_tag[2]));
        }
        out.insert(tag.clone(), value);
    }
    Value::Object(out)
}

/// Run the analysis of one capture in this process. Used by `inkinbox analyse`.
/// Read every confirmed sample of a one-line capture (words, Evaluate or
/// held-out line) with line models from local directories (M2.10
/// candidates), with the site's decoder and each sample's output type.
/// Each directory holds `model.safetensors`, `model.alphabet.txt` and
/// `lm/{fr-4,en-4,math-5}.lm`. One row per model and sample: the private
/// truth and the best reading, for the caller to score; nothing is written.
pub fn read_lines(l: &Loaded, models: &[(String, PathBuf)]) -> Result<Vec<Value>, String> {
    if matches!(l.capture.kind, Kind::Math | Kind::Multiline) {
        return Err("read-lines reads one-line captures only".into());
    }
    let mut rows = Vec::new();
    for (name, dir) in models {
        let read =
            |f: &str| fs::read(dir.join(f)).map_err(|e| format!("{}: {e}", dir.join(f).display()));
        let line = Line::from_files(name, read)?.with_lexicons(read)?;
        for s in l.capture.samples.iter().filter(|s| s.confirmed) {
            let entry = l.entry(&s.id);
            let output = output_type(entry);
            let ink = l.ink(&s.id)?;
            // Every decoding arm in the same pass: a test capture is read once.
            for decoding in Decoding::ALL {
                let top = line
                    .read_with(&ink, &l.capture.language, output, decoding)?
                    .first()
                    .and_then(|c| c["text"].as_str())
                    .unwrap_or("")
                    .to_string();
                rows.push(json!({
                    "model": name, "decoding": decoding.name(), "sample": s.id,
                    "prompt": s.prompt, "category": entry.and_then(|e| e["category"].as_str()),
                    "output_type": output_name(entry), "truth": s.text, "top": top,
                }));
            }
        }
    }
    Ok(rows)
}

pub fn run(ctx: &Context, settings: &Settings, id: &str) -> Result<Value, String> {
    let loaded = store::open(ctx, id)?;
    let capture_dir = loaded.analysis_dir.clone();
    util::private_dir(&dir(&capture_dir)).map_err(|e| e.to_string())?;
    let (_, started) = util::now();
    let pid = u64::from(std::process::id());
    let fail = |e: String| {
        let _ = write_status(
            &capture_dir,
            &json!({"state": "failed", "pid": pid, "started": started, "error": e}),
        );
        e
    };
    match analyse(&loaded, settings, &started, pid) {
        Ok(v) => Ok(v),
        Err(e) => Err(fail(e)),
    }
}

fn analyse(l: &Loaded, settings: &Settings, started: &str, pid: u64) -> Result<Value, String> {
    let kind = l.capture.kind;
    let bundles = settings.bundles(kind)?;
    let math = match bundles.iter().find(|v| v.family == Family::Math) {
        Some(v) => Some(MathReader::load(v)?),
        None => None,
    };
    let prior = match bundles.iter().find(|v| v.family == Family::Prior) {
        Some(v) => {
            let text = String::from_utf8(read_file(v, "math/latex-prior.tsv")?)
                .map_err(|_| format!("{}: not UTF-8", v.tag))?;
            Some(LatexPrior::from_text(&text).map_err(|e| format!("{}: {e}", v.tag))?)
        }
        None => None,
    };
    let mut readers: Vec<(String, Reader)> = Vec::new();
    for v in &bundles {
        if v.family == Family::Line {
            readers.push((v.tag.to_string(), Reader::Line(Box::new(Line::load(v)?))));
        }
    }
    if let Some(m) = &math {
        readers.push((settings.math_model.clone(), Reader::Math(m, None)));
        if let (Some(p), Some(label)) = (&prior, settings.prior_label()) {
            readers.push((
                label,
                Reader::Math(m, Some((p, settings.math_prior_weight))),
            ));
        }
    }
    let tags: Vec<String> = readers.iter().map(|(t, _)| t.clone()).collect();
    let multiline = is_multiline(l);
    // The diagnostic list: dev samples only; its test samples stay unread.
    let samples: Vec<&crate::capture::Sample> = l
        .capture
        .samples
        .iter()
        .filter(|s| crate::registry::page_readable(&l.capture, s))
        .collect();
    let diagnostic = diagnostic_tags(l);
    let total = samples.len() * readers.len();
    let done = AtomicUsize::new(0);
    let status_lock = Mutex::new(());
    let progress = |done: usize| {
        let _guard = status_lock.lock();
        let _ = write_status(
            &l.analysis_dir,
            &json!({"state": "running", "pid": pid, "started": started, "done": done, "total": total}),
        );
    };
    progress(0);
    let threads = settings.threads.clamp(1, 2);
    let results: Mutex<Map<String, Value>> = Mutex::new(Map::new());
    std::thread::scope(|scope| {
        for worker in 0..threads {
            let (samples, readers, done, results, progress, diagnostic) =
                (&samples, &readers, &done, &results, &progress, &diagnostic);
            scope.spawn(move || {
                for s in samples.iter().skip(worker).step_by(threads) {
                    let entry = l.entry(&s.id);
                    let output = output_type(entry);
                    let mut per_model = Map::new();
                    let ink = l.ink(&s.id);
                    // A multi-line text: segmented into lines, each line read
                    // by the line models (maths stay one formula).
                    let lines = match &ink {
                        Ok(ink) if multiline => Some(segment_lines(ink)),
                        _ => None,
                    };
                    // A multi-line capture: the truth's lines, none for a free
                    // prompt (the writer chose the breaks). Raw InkML: the prompt.
                    let expected_text = match kind {
                        Kind::Multiline if entry.is_some_and(|e| e["lines"].is_null()) => "",
                        Kind::Multiline => s.text.as_str(),
                        _ => s.prompt.as_str(),
                    };
                    let expected: Vec<&str> = expected_text
                        .lines()
                        .map(str::trim)
                        .filter(|t| !t.is_empty())
                        .collect();
                    for (tag, reader) in readers {
                        if let (Some(lines), Ok(ink), Reader::Line(r)) = (&lines, &ink, reader) {
                            per_model.insert(
                                tag.clone(),
                                score_lines(
                                    &s.text,
                                    &expected,
                                    lines.iter().map(|line| {
                                        r.read(&line_ink(ink, line), &l.capture.language, output)
                                    }),
                                ),
                            );
                            progress(done.fetch_add(1, Ordering::SeqCst) + 1);
                            continue;
                        }
                        let reading = ink.clone().and_then(|ink| match reader {
                            Reader::Line(r) => r.read(&ink, &l.capture.language, output),
                            Reader::Math(r, prior) => r.read(&ink, *prior),
                        });
                        per_model.insert(
                            tag.clone(),
                            match reading {
                                Ok(nbest) => score(kind, &s.text, nbest),
                                Err(e) => json!({"error": e}),
                            },
                        );
                        progress(done.fetch_add(1, Ordering::SeqCst) + 1);
                    }
                    let mut row = json!({
                        "output_type": if kind == Kind::Math { "math" } else { output_name(entry) },
                        "models": per_model,
                    });
                    if let Some(d) = diagnostic.get(&s.prompt) {
                        row["category"] = json!(d.category);
                        row["step"] = json!(d.step);
                        row["vocabulary"] = json!(d.vocabulary);
                    }
                    if let Some(lines) = &lines {
                        row["segmentation"] = json!({
                            "expected": expected.len(),
                            "lines": lines.iter().map(|line| json!({
                                "strokes": line.strokes, "box": line.bbox, "slope": line.slope,
                            })).collect::<Vec<_>>(),
                        });
                    }
                    results.lock().unwrap().insert(s.id.clone(), row);
                }
            });
        }
    });
    let samples = results.into_inner().unwrap();
    let (_, finished) = util::now();
    let value = json!({
        "version": RESULTS_VERSION,
        "capture": l.id,
        "zip_sha256": l.sha256,
        "kind": kind.as_str(),
        "started": started,
        "finished": finished,
        "threads": threads,
        "models": bundles.iter().map(|v| json!({
            "tag": v.tag, "revision": v.revision, "weights_sha256": v.weights_sha256(),
        })).collect::<Vec<_>>(),
        "readings": tags,
        "prior_weight": if prior.is_some() { json!(settings.math_prior_weight) } else { Value::Null },
        "metric": if kind == Kind::Math { "LaTeX token error rate" } else { "strict CER" },
        "skipped_unconfirmed": l.capture.samples.iter().filter(|s| !s.confirmed).count(),
        "skipped_test": l.capture.samples.iter()
            .filter(|s| s.confirmed && !crate::registry::page_readable(&l.capture, s)).count(),
        "aggregates": aggregate(&samples, &tags),
        "samples": samples,
    });
    util::replace(&results_path(&l.analysis_dir), value.to_string().as_bytes())
        .map_err(|e| e.to_string())?;
    write_status(
        &l.analysis_dir,
        &json!({"state": "done", "pid": pid, "started": started, "finished": finished,
                "done": total, "total": total}),
    )?;
    Ok(value)
}

/// Category, step and vocabulary of each prompt of a diagnostic capture
/// (`math-v5`), by prompt id; empty for any other capture.
fn diagnostic_tags(l: &Loaded) -> BTreeMap<String, inkcommons_eval::math_prompts::Diagnostic> {
    use inkcommons_eval::math_prompts;
    if !crate::registry::diagnostic(&l.capture) {
        return BTreeMap::new();
    }
    math_prompts::list_in(math_prompts::LIST_ID, 5)
        .map(|list| {
            list.prompts
                .into_iter()
                .filter_map(|p| Some((p.id, p.diagnostic?)))
                .collect()
        })
        .unwrap_or_default()
}

/// A text over several lines, segmented into lines before reading: a
/// multi-line capture, or a words capture of raw InkML marked multi-line.
pub fn is_multiline(l: &Loaded) -> bool {
    l.capture.kind == Kind::Multiline
        || (l.capture.kind == Kind::Words && l.manifest["lines"] == "multi")
}

/// Score a multi-line reading: the lines' best readings joined by spaces
/// against the whole reference (`reference`, lines joined by spaces), and
/// each line against the expected line of the same rank when the line
/// counts agree.
pub fn score_lines(
    reference: &str,
    expected: &[&str],
    lines: impl Iterator<Item = Result<Vec<Value>, String>>,
) -> Value {
    let readings: Vec<Result<Vec<Value>, String>> = lines.collect();
    if let Some(Err(e)) = readings.iter().find(|r| r.is_err()) {
        return json!({"error": e});
    }
    let readings: Vec<Vec<Value>> = readings.into_iter().flatten().collect();
    let top = |n: &[Value]| {
        n.first()
            .and_then(|c| c["text"].as_str())
            .unwrap_or("")
            .to_string()
    };
    let joined = readings
        .iter()
        .map(|n| top(n))
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let mut v = score(Kind::Words, reference, vec![json!({"text": joined})]);
    let aligned = readings.len() == expected.len();
    v["lines"] = json!(readings
        .iter()
        .enumerate()
        .map(|(i, n)| {
            if aligned {
                let mut line = score(Kind::Words, expected[i], n.clone());
                line["reference"] = json!(expected[i]);
                line
            } else {
                json!({"top": top(n), "reference": null})
            }
        })
        .collect::<Vec<_>>());
    v["line_counts"] = json!({"found": readings.len(), "expected": expected.len()});
    v
}

/// True if cached results were made from this ZIP with these models.
pub fn current(results: &Value, l: &Loaded, settings: &Settings) -> bool {
    let tags: Vec<&str> = results["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["tag"].as_str())
        .collect();
    let pins_match = results["models"].as_array().into_iter().flatten().all(|m| {
        models::pinned(m["tag"].as_str().unwrap_or(""))
            .and_then(|p| {
                p.files
                    .iter()
                    .find(|(f, _)| f.ends_with(".safetensors") || f.ends_with(".tsv"))
            })
            .is_some_and(|(_, s)| m["weights_sha256"] == *s)
    });
    let readings: Vec<&str> = results["readings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    // Multi-line texts analysed before line segmentation are stale.
    let segmented = !is_multiline(l)
        || results["samples"]
            .as_object()
            .is_some_and(|m| m.values().all(|s| s.get("segmentation").is_some()));
    results["zip_sha256"] == l.sha256.as_str()
        && segmented
        && pins_match
        && tags == settings.tags(l.capture.kind)
        && readings == settings.labels(l.capture.kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_samples_aggregate_per_category_step_and_vocabulary() {
        let row = |category: &str, step: u8, vocabulary: &str, exact: bool, errors: u64| {
            json!({"output_type": "math", "category": category, "step": step,
                   "vocabulary": vocabulary,
                   "models": {"m": {"exact": exact, "errors": errors, "length": 4}}})
        };
        let samples: Map<String, Value> = [
            ("a", row("lookalikes", 5, "v1", true, 0)),
            ("b", row("lookalikes", 5, "v1", false, 2)),
            ("c", row("logic", 7, "v2", false, 4)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        let g = &aggregate(&samples, &["m".into()])["m"];
        assert_eq!(
            g["by_category"]["lookalikes"],
            json!({"samples": 2, "exact": 1, "rate": 0.25})
        );
        assert_eq!(g["by_category"]["logic"]["rate"], 1.0);
        assert_eq!(g["by_step"]["5"]["samples"], 2);
        assert_eq!(g["by_vocabulary"]["v2"]["exact"], 0);
        // Other captures have no tags, and no such tables.
        let plain: Map<String, Value> =
            [("a".to_string(), json!({"models": {"m": {"exact": true}}}))]
                .into_iter()
                .collect();
        assert!(aggregate(&plain, &["m".into()])["m"]
            .get("by_category")
            .is_none());
    }

    #[test]
    fn alignment_names_accent_case_and_missing_characters() {
        let (segments, counts) = align("été", "ete");
        assert_eq!(counts["accent_lost"], 2);
        assert_eq!(segments.len(), 3);
        let (_, counts) = align("Chat", "chat");
        assert_eq!(counts["case"], 1);
        let (_, counts) = align("chats", "chat");
        assert_eq!(counts["missing_letter"], 1);
        let (_, counts) = align("x+1", "x+7");
        assert_eq!(counts["digit"], 1);
        let (_, counts) = align("ab", "abc");
        assert_eq!(counts["extra_letter"], 1);
        let (segments, counts) = align("abc", "abc");
        assert!(counts.is_empty());
        assert_eq!(segments.len(), 1);
        assert_eq!(segments[0]["h"], "abc");
        let (_, counts) = align("É", "e");
        assert_eq!(counts["case_and_accent"], 1);
    }

    #[test]
    fn latex_tokens_split_commands_and_characters() {
        assert_eq!(
            latex_tokens(r"\frac{a}{2} \leq \{x\}"),
            vec![r"\frac", "{", "a", "}", "{", "2", "}", r"\leq", r"\{", "x", r"\}"]
        );
    }

    #[test]
    fn scores_count_exact_and_nbest_rank() {
        let nbest = vec![
            json!({"text": "ete", "score": 0.6}),
            json!({"text": "été", "score": 0.3}),
        ];
        let s = score(Kind::Words, "été", nbest);
        assert_eq!(s["exact"], false);
        assert_eq!(s["errors"], 2);
        assert_eq!(s["in_nbest"], 2);
        let m = score(
            Kind::Math,
            "x^{2}",
            vec![json!({"text": "x^{2}", "score": 1.0})],
        );
        assert_eq!(m["exact"], true);
        assert_eq!(m["rate"], 0.0);
        let mut samples = Map::new();
        samples.insert(
            "word-0001".into(),
            json!({"output_type": "text", "models": {"a": s}}),
        );
        let agg = aggregate(&samples, &["a".to_string()]);
        assert_eq!(agg["a"]["samples"], 1);
        assert_eq!(agg["a"]["categories"]["accent_lost"], 2);
        assert_eq!(agg["a"]["by_output_type"]["text"]["exact"], 0);
    }

    #[test]
    fn multiline_scores_each_line_and_the_whole() {
        let n = |t: &str| Ok(vec![json!({"text": t, "score": 1.0})]);
        let v = score_lines(
            "abc def ghi",
            &["abc def", "ghi"],
            vec![n("abc def"), n("ghx")].into_iter(),
        );
        assert_eq!(v["top"], "abc def ghx");
        assert_eq!(v["exact"], false);
        assert_eq!(v["lines"][0]["exact"], true);
        assert_eq!(v["lines"][0]["reference"], "abc def");
        assert_eq!(v["lines"][1]["rate"], 1.0 / 3.0);
        assert_eq!(v["line_counts"], json!({"found": 2, "expected": 2}));
        // Line counts differ: whole-text score only, lines unscored.
        let v = score_lines(
            "abc def ghi",
            &["abc def", "ghi"],
            vec![n("abc def ghi")].into_iter(),
        );
        assert_eq!(v["exact"], true);
        assert!(v["lines"][0]["reference"].is_null());
        assert_eq!(v["line_counts"]["found"], 1);
        // An error on any line is the model's error.
        let e = score_lines("a", &["a"], vec![Err("boom".to_string())].into_iter());
        assert_eq!(e["error"], "boom");
    }
}
