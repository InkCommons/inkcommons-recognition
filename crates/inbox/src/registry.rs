//! The routing registry: the maintainer's decisions on filed captures, kept
//! in `$INKCOMMONS_PRIVATE/registry.toml` (mode 600). It is append-only: each
//! decision is a `[[decision]]` table with its time and author, and the
//! current route of a sample is the last decision naming it. Training and
//! evaluation kits read it through [`effective`] or `inkinbox registry list`.
//! Format: docs/data/registry.md.
use crate::capture::Kind;
use crate::store::{self, Loaded};
use crate::util;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub const FILE: &str = "registry.toml";
pub const VERSION: u32 = 1;
pub const SPLITS: [&str; 3] = ["eval-private", "test", "dev"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Route {
    /// Private evaluation set, in `split`.
    Eval,
    /// Pool of the next training run (training happens elsewhere, later).
    Train,
    /// Bad sample: wrong prompt, accidental stroke. Neither eval nor train.
    Exclude,
    /// Undo: no route.
    Clear,
}

impl Route {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "eval" => Some(Self::Eval),
            "train" => Some(Self::Train),
            "exclude" => Some(Self::Exclude),
            "clear" => Some(Self::Clear),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Eval => "eval",
            Self::Train => "train",
            Self::Exclude => "exclude",
            Self::Clear => "clear",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    /// UTC time, `YYYY-MM-DDTHH:MM:SSZ`.
    pub at: String,
    /// Who decided: the proxy user, `token`, or `<login> (cli)`.
    pub by: String,
    /// Capture id: the folder under `captures/`.
    pub capture: String,
    /// SHA-256 of the capture ZIP, so a decision never applies to other bytes.
    pub zip_sha256: String,
    /// `words` or `math`.
    pub kind: String,
    pub route: Route,
    /// Evaluation split, for `eval` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<String>,
    /// Samples the decision applies to.
    pub samples: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// A capture metadata correction declared by the writer after the upload
/// (`inkinbox registry correct`). The received ZIP and its manifest are never
/// changed: views show the corrected value next to the original.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Correction {
    /// UTC time, `YYYY-MM-DDTHH:MM:SSZ`.
    pub at: String,
    pub by: String,
    pub capture: String,
    pub zip_sha256: String,
    /// The corrected field: `input` (the input method).
    pub field: String,
    /// Corrected value.
    pub value: String,
    /// Value recorded in the manifest.
    pub original: String,
    pub note: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Registry {
    pub version: u32,
    #[serde(default, rename = "decision")]
    pub decisions: Vec<Decision>,
    #[serde(default, rename = "correction", skip_serializing_if = "Vec::is_empty")]
    pub corrections: Vec<Correction>,
}

/// The latest correction of a field of a capture (these bytes), if any.
pub fn corrected<'a>(
    r: &'a Registry,
    capture: &str,
    sha: &str,
    field: &str,
) -> Option<&'a Correction> {
    r.corrections
        .iter()
        .rev()
        .find(|c| c.capture == capture && c.zip_sha256 == sha && c.field == field)
}

/// Record a correction of the input method declared by the writer, and add
/// a dated line to the capture's `CONSENT.md` (or `NOTE.md`). The ZIP and its
/// manifest stay byte-identical. Returns the correction written.
pub fn correct_input(
    private_root: &Path,
    l: &Loaded,
    value: &str,
    note: &str,
    by: &str,
) -> Result<Correction, String> {
    if !crate::capture::INPUT_METHODS.contains(&value) {
        return Err(format!(
            "unknown input method: one of {}",
            crate::capture::INPUT_METHODS.join(", ")
        ));
    }
    let note = note.trim();
    if note.is_empty() || note.chars().count() > 200 || note.chars().any(char::is_control) {
        return Err(
            "give a --note of one line, at most 200 characters (who declared it, when)".into(),
        );
    }
    let mut r = load(private_root)?;
    let current = corrected(&r, &l.id, &l.sha256, "input")
        .map(|c| c.value.clone())
        .unwrap_or_else(|| l.capture.input.clone());
    if current == value {
        return Err(format!("the input method is already {value}"));
    }
    let (_, at) = util::now();
    let c = Correction {
        at: at.clone(),
        by: by.to_string(),
        capture: l.id.clone(),
        zip_sha256: l.sha256.clone(),
        field: "input".into(),
        value: value.to_string(),
        original: l.capture.input.clone(),
        note: note.to_string(),
    };
    r.corrections.push(c.clone());
    save(private_root, &r)?;
    // The generated note next to the capture says it too.
    for name in ["CONSENT.md", "NOTE.md"] {
        let p = l.dir.join(name);
        if fs::symlink_metadata(&p).is_ok_and(|m| m.is_file()) {
            let mut text = fs::read_to_string(&p).map_err(|e| e.to_string())?;
            if !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&format!(
                "- Correction {at}: input method {value}, declared by the writer after the upload \
                 (recorded in the ZIP: {}). Note: {note}. The ZIP is unchanged.\n",
                c.original
            ));
            util::replace(&p, text.as_bytes()).map_err(|e| e.to_string())?;
            break;
        }
    }
    Ok(c)
}

/// Current route of one sample.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Current {
    pub route: Route,
    pub split: Option<String>,
    pub at: String,
    pub by: String,
}

pub fn path(private_root: &Path) -> std::path::PathBuf {
    private_root.join(FILE)
}

pub fn load(private_root: &Path) -> Result<Registry, String> {
    let p = path(private_root);
    let text = match fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Registry {
                version: VERSION,
                decisions: Vec::new(),
                corrections: Vec::new(),
            })
        }
        Err(e) => return Err(format!("{FILE}: {e}")),
    };
    let r: Registry = toml::from_str(&text).map_err(|e| format!("{FILE}: {e}"))?;
    if r.version != VERSION {
        return Err(format!("{FILE}: unsupported version {}", r.version));
    }
    Ok(r)
}

fn save(private_root: &Path, r: &Registry) -> Result<(), String> {
    let body = toml::to_string(r).map_err(|e| e.to_string())?;
    let text = format!(
        "# Routing registry of inkinbox. Private: never in a repository or on the Hub.\n\
         # Append-only; the last decision naming a sample wins. Format: docs/data/registry.md\n{body}"
    );
    util::replace(&path(private_root), text.as_bytes()).map_err(|e| e.to_string())
}

/// Current routes by capture id and ZIP SHA-256, then sample.
pub type Routes = BTreeMap<(String, String), BTreeMap<String, Current>>;

/// Current route of every sample, by capture id and ZIP SHA-256, then sample.
pub fn effective(r: &Registry) -> Routes {
    let mut out: BTreeMap<(String, String), BTreeMap<String, Current>> = BTreeMap::new();
    for d in &r.decisions {
        let samples = out
            .entry((d.capture.clone(), d.zip_sha256.clone()))
            .or_default();
        for s in &d.samples {
            if d.route == Route::Clear {
                samples.remove(s);
            } else {
                samples.insert(
                    s.clone(),
                    Current {
                        route: d.route,
                        split: d.split.clone(),
                        at: d.at.clone(),
                        by: d.by.clone(),
                    },
                );
            }
        }
    }
    out
}

/// Current routes of one capture's samples.
pub fn routes(r: &Registry, l: &Loaded) -> BTreeMap<String, Current> {
    effective(r)
        .remove(&(l.id.clone(), l.sha256.clone()))
        .unwrap_or_default()
}

/// The reserved split a maths capture's prompt list belongs to: lists 1 and
/// 3 (`math-v1`, `math-v3`) are test, list 2 (`math-v2`) dev. Such captures
/// never go to training. The Evaluate page's list (`math-eval-v1`, intake
/// split `eval-extra`) is not reserved: it may go to `eval-private` and,
/// when the contributor allowed training, to training.
pub fn reserved(c: &crate::capture::Capture) -> Option<&'static str> {
    match (c.kind, c.split) {
        (Kind::Math, Some("test")) => Some("test"),
        (Kind::Math, Some("valid")) => Some("dev"),
        // Multi-line captures are evaluation only, whatever the uses: a
        // capture with any test-prompt sample counts as test.
        (Kind::Multiline, Some("test")) => Some("test"),
        (Kind::Multiline, _) => Some("dev"),
        // Held-out line captures (line-heldout-v1): one split per capture,
        // evaluation only.
        (Kind::Line, Some("test")) => Some("test"),
        (Kind::Line, _) => Some("dev"),
        _ => None,
    }
}

/// The dataset register this build checks training inputs against.
const REGISTER: &str = include_str!("../../../data/datasets.toml");
/// Register entry of words captures from the capture page.
pub const WORDS_DATASET: &str = "inkcommons-volunteer-words-v1";

/// Register entry whose training permission governs the capture, if any.
/// Only volunteer words captures map to an entry here: the maintainer's own
/// ink (`own_captures`) is outside the volunteer collections, and maths,
/// multi-line and held-out line captures are barred from training by their
/// reserved prompt lists ([`reserved`]).
pub fn dataset(l: &Loaded) -> Option<&'static str> {
    (l.capture.kind == Kind::Words && !l.own).then_some(WORDS_DATASET)
}

/// Why the dataset register bars the capture from training, if it does
/// (`inkcommons_eval::manifest::training_refusal`).
pub fn register_refusal(l: &Loaded) -> Option<String> {
    dataset(l).and_then(|id| inkcommons_eval::manifest::training_refusal(REGISTER, id))
}

/// Whitespace collapsed, for comparing texts.
fn norm(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every text of a held-out test or dev half, with where it comes from:
/// the maths lists 1 to 5 (test and dev prompts, written and canonical
/// LaTeX), the held-out line list and the multi-line list. The Evaluate
/// page's maths list (`eval-extra`) and the contributor path are not sealed.
fn sealed_texts() -> &'static BTreeMap<String, String> {
    static SEALED: std::sync::OnceLock<BTreeMap<String, String>> = std::sync::OnceLock::new();
    SEALED.get_or_init(|| {
        use inkcommons_eval::{line_prompts, math_prompts, multiline_prompts};
        let mut out = BTreeMap::new();
        for version in 1..=9 {
            let Some(list) = math_prompts::list_version(version) else {
                continue;
            };
            for p in &list.prompts {
                let half = if p.split == "test" { "test" } else { "dev" };
                let place = format!("maths list {version}, {half} prompt {}", p.id);
                out.entry(norm(&p.canonical)).or_insert(place.clone());
                out.entry(norm(&p.latex)).or_insert(place);
            }
        }
        for p in line_prompts::repository().prompts {
            out.entry(norm(&p.text))
                .or_insert(format!("held-out line list, {} prompt {}", p.split, p.id));
        }
        for p in multiline_prompts::repository().prompts {
            out.entry(norm(&p.truth()))
                .or_insert(format!("multi-line list, {} prompt {}", p.split, p.id));
        }
        out.remove("");
        out
    })
}

/// Where a sample's text is sealed for evaluation, if it is the text of a
/// held-out test or dev prompt, whatever the capture's kind or list: its
/// formula or text must never reach training, even written by another
/// writer on another page.
pub fn sealed(s: &crate::capture::Sample) -> Option<&'static str> {
    let texts = sealed_texts();
    [&s.text, &s.prompt]
        .into_iter()
        .find_map(|t| texts.get(&norm(t)).map(String::as_str))
}

/// Whether a capture's samples carry their prompt's split: multi-line
/// captures and maths lists 4 and 5 (`math-v4`, `math-v5`: dev and test prompts in one list).
fn per_sample(c: &crate::capture::Capture) -> bool {
    c.kind == Kind::Multiline || c.samples.iter().any(|s| s.split.is_some())
}

/// The registry split of a multi-line sample: its prompt's split, `test`,
/// or `dev` for the corpus split `valid`.
fn sample_split(s: &crate::capture::Sample) -> Option<&'static str> {
    match s.split {
        Some("test") => Some("test"),
        Some(_) => Some("dev"),
        None => None,
    }
}

/// A maths capture on a final test list (`math-v1`, `math-v3`), a `math-v4` or `math-v5`
/// capture or a multi-line capture with any sample on a test prompt: read once only, by
/// the training agent's final report, never analysed from the page.
pub fn test_list(c: &crate::capture::Capture) -> bool {
    reserved(c) == Some("test")
}

/// A capture of the maths diagnostic list (`math-v5`): its dev samples are
/// analysed from the page and scored per category; its test samples are
/// never read there, they stay read once only for a final report.
pub fn diagnostic(c: &crate::capture::Capture) -> bool {
    c.kind == Kind::Math && c.list == "math-v5"
}

/// Whether the page's analysis may read a sample: every confirmed sample,
/// except the test samples of a diagnostic capture.
pub fn page_readable(c: &crate::capture::Capture, s: &crate::capture::Sample) -> bool {
    s.confirmed && !(diagnostic(c) && s.split == Some("test"))
}

/// Evaluation splits a capture may go to. Maths prompt lists fix it: test,
/// dev, or `eval-private` for the Evaluate page's list (`eval-extra`,
/// prompts disjoint from test and dev).
pub fn eval_splits(c: &crate::capture::Capture) -> Vec<&'static str> {
    match (reserved(c), c.kind, c.split) {
        // Multi-line: the splits of its samples' prompts.
        // Multi-line, and maths list 4 whose prompts carry their own split:
        // the splits of its samples' prompts.
        (_, Kind::Multiline, _) | (_, Kind::Math, _) if per_sample(c) => {
            let mut splits: Vec<&'static str> = c.samples.iter().filter_map(sample_split).collect();
            splits.sort();
            splits.dedup();
            splits
        }
        (Some(r), _, _) => vec![r],
        (None, Kind::Math, Some(_)) => vec!["eval-private"],
        _ => SPLITS.to_vec(),
    }
}

/// A routing request, as checked against the capture.
#[derive(Clone, Debug)]
pub struct Request {
    pub route: Route,
    pub split: Option<String>,
    /// None: every sample of the capture.
    pub samples: Option<Vec<String>>,
    /// Required for the `test` split: the maintainer saw the warning.
    pub confirm_test: bool,
    pub note: String,
}

/// Check a request against the contributor's uses and the reserved splits.
/// Returns the samples it applies to.
pub fn check(r: &Registry, l: &Loaded, req: &Request) -> Result<Vec<String>, String> {
    let c = &l.capture;
    let all = l.sample_ids();
    let samples = match &req.samples {
        None => all.clone(),
        Some(list) => {
            if list.is_empty() || list.len() > all.len() {
                return Err("choose at least one sample".into());
            }
            for s in list {
                if !store::valid_sample(s) || !all.contains(s) {
                    return Err("unknown sample".into());
                }
            }
            let mut list = list.clone();
            list.sort();
            list.dedup();
            list
        }
    };
    if req.note.chars().count() > 200 || req.note.chars().any(char::is_control) {
        return Err("the note must be one line of at most 200 characters".into());
    }
    if req.route != Route::Eval && req.split.is_some() {
        return Err("a split applies to eval only".into());
    }
    match req.route {
        Route::Eval => {
            if !c.evaluation {
                return Err("the contributor did not allow evaluation".into());
            }
            let split = req
                .split
                .as_deref()
                .ok_or("choose the evaluation split explicitly")?;
            if !SPLITS.contains(&split) {
                return Err("unknown split".into());
            }
            if split == "test" && !req.confirm_test {
                return Err(
                    "the test split is read once only: confirm the warning to use it".into(),
                );
            }
            let splits = eval_splits(c);
            if !splits.contains(&split) {
                return Err(format!(
                    "this capture's prompt list fixes its split: {}",
                    splits.join(" or ")
                ));
            }
            if per_sample(c)
                && c.samples
                    .iter()
                    .any(|s| samples.contains(&s.id) && sample_split(s) != Some(split))
            {
                return Err(
                    "each sample goes to the split of its prompt: choose the dev or test samples apart"
                        .into(),
                );
            }
        }
        Route::Train => {
            if !c.training {
                return Err("the contributor did not allow training".into());
            }
            if let Some(why) = register_refusal(l) {
                return Err(format!("not for training: {why}"));
            }
            // Only the reserved test and dev lists are barred; math-eval-v1
            // trains like any other capture whose contributor allowed it.
            if reserved(c).is_some() {
                return Err(
                    "this capture uses a reserved test or dev prompt list: not for training".into(),
                );
            }
            // By content: a held-out test or dev text, in any capture.
            if let Some((id, place)) = c
                .samples
                .iter()
                .filter(|s| samples.contains(&s.id))
                .find_map(|s| sealed(s).map(|p| (&s.id, p)))
            {
                return Err(format!(
                    "{id} is the text of {place}, sealed for evaluation: it may go to eval, \
                     never to training"
                ));
            }
            let current = routes(r, l);
            if samples.iter().any(|s| {
                current.get(s).is_some_and(|cur| {
                    cur.route == Route::Eval && cur.split.as_deref() != Some("eval-private")
                })
            }) {
                return Err(
                    "some samples are in a reserved test or dev split: clear them first".into(),
                );
            }
        }
        Route::Exclude | Route::Clear => {}
    }
    Ok(samples)
}

/// Remove every decision and correction of the captures `erased` selects
/// (by capture id and ZIP SHA-256; an erasure). With `write` false, only
/// count them. Returns the number of records removed.
pub fn remove(
    private_root: &Path,
    erased: impl Fn(&str, &str) -> bool,
    write: bool,
) -> Result<usize, String> {
    let mut r = load(private_root)?;
    let before = r.decisions.len() + r.corrections.len();
    r.decisions.retain(|d| !erased(&d.capture, &d.zip_sha256));
    r.corrections.retain(|c| !erased(&c.capture, &c.zip_sha256));
    let removed = before - r.decisions.len() - r.corrections.len();
    if write && removed > 0 {
        save(private_root, &r)?;
    }
    Ok(removed)
}

/// Current routes without the training routes of captures whose writer
/// withdrew training (restricted in the consent register). What training
/// manifests read; fails if the consent register cannot be read.
pub fn effective_for_training(private_root: &Path, r: &Registry) -> Result<Routes, String> {
    let blocked = crate::consent::restricted_shas(private_root)?;
    let mut all = effective(r);
    for ((_, sha), samples) in all.iter_mut() {
        if blocked.contains(sha) {
            samples.retain(|_, c| c.route != Route::Train);
        }
    }
    Ok(all)
}

/// Check and record a decision. Returns the decision written.
pub fn decide(
    private_root: &Path,
    l: &Loaded,
    req: &Request,
    by: &str,
) -> Result<Decision, String> {
    let mut r = load(private_root)?;
    let samples = check(&r, l, req)?;
    if req.route == Route::Train
        && crate::consent::restricted_shas(private_root)?.contains(&l.sha256)
    {
        return Err("the writer withdrew training (consent register): not for training".into());
    }
    let (_, at) = util::now();
    let d = Decision {
        at,
        by: by.to_string(),
        capture: l.id.clone(),
        zip_sha256: l.sha256.clone(),
        kind: l.capture.kind.as_str().to_string(),
        route: req.route,
        split: if req.route == Route::Eval {
            req.split.clone()
        } else {
            None
        },
        samples,
        note: req.note.clone(),
    };
    r.decisions.push(d.clone());
    save(private_root, &r)?;
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decision(route: Route, split: Option<&str>, samples: &[&str]) -> Decision {
        Decision {
            at: "2026-12-19T12:00:00Z".into(),
            by: "scelles".into(),
            capture: "c".into(),
            zip_sha256: "0".repeat(64),
            kind: "words".into(),
            route,
            split: split.map(String::from),
            samples: samples.iter().map(|s| s.to_string()).collect(),
            note: String::new(),
        }
    }

    #[test]
    fn the_register_bars_volunteer_words_from_training() {
        let why = inkcommons_eval::manifest::training_refusal(REGISTER, WORDS_DATASET)
            .expect("inkcommons-volunteer-words-v1 is never a training input");
        assert!(why.contains("prohibited"), "{why}");
    }

    #[test]
    fn last_decision_wins_and_clear_removes() {
        let r = Registry {
            version: 1,
            decisions: vec![
                decision(Route::Train, None, &["word-0001", "word-0002"]),
                decision(Route::Exclude, None, &["word-0002"]),
                decision(Route::Clear, None, &["word-0001"]),
            ],
            corrections: Vec::new(),
        };
        let e = effective(&r);
        let samples = &e[&("c".to_string(), "0".repeat(64))];
        assert_eq!(samples.len(), 1);
        assert_eq!(samples["word-0002"].route, Route::Exclude);
    }

    fn sample(text: &str) -> crate::capture::Sample {
        crate::capture::Sample {
            id: "word-0001".into(),
            prompt: text.into(),
            text: text.into(),
            confirmed: true,
            strokes: 1,
            reading: None,
            split: None,
        }
    }

    #[test]
    fn texts_of_held_out_halves_are_sealed_whatever_the_capture() {
        use inkcommons_eval::math_prompts;
        // Maths lists 4 and 5: every test and dev prompt, canonical or as written.
        for version in [4, 5] {
            let list = math_prompts::list_version(version).unwrap();
            for half in ["test", "valid"] {
                let p = list.prompts.iter().find(|p| p.split == half).unwrap();
                for text in [&p.canonical, &p.latex] {
                    let place = sealed(&sample(text)).unwrap_or_else(|| panic!("{text}"));
                    assert!(
                        place.starts_with(&format!("maths list {version}")),
                        "{place}"
                    );
                }
            }
        }
        let v4 = math_prompts::list_version(4).unwrap();
        for id in ["u21", "u60"] {
            let p = v4.get(id).unwrap();
            assert!(sealed(&sample(&p.canonical)).is_some(), "{id}");
        }
        // Held-out line texts, test and dev, spaces collapsed.
        assert_eq!(
            sealed(&sample(" a  d g ")),
            Some("held-out line list, test prompt h09")
        );
        assert_eq!(
            sealed(&sample("b d")),
            Some("held-out line list, dev prompt h01")
        );
        // Ordinary texts and the contributor path's letters are not.
        for free in ["chat", "été", "bd", "a"] {
            assert_eq!(sealed(&sample(free)), None, "{free}");
        }
    }

    #[test]
    fn toml_round_trip_keeps_every_field() {
        let r = Registry {
            version: 1,
            decisions: vec![decision(Route::Eval, Some("eval-private"), &["word-0001"])],
            corrections: Vec::new(),
        };
        let text = toml::to_string(&r).unwrap();
        assert!(text.contains("[[decision]]"), "{text}");
        let back: Registry = toml::from_str(&text).unwrap();
        assert_eq!(back.decisions, r.decisions);
        assert!(toml::from_str::<Registry>("version = 1\n[[decision]]\nfoo = 1\n").is_err());
    }
}
