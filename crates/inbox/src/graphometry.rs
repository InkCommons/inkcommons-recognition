//! Style profile of one writer from training-routed captures (ADR 0043).
//!
//! Only samples whose current route is `train` feed a profile: never dev,
//! test or private evaluation samples, never captures whose writer withdrew
//! training or that the dataset register bars, never samples whose text is a
//! held-out prompt. The profile is personal data: it is written with mode 600,
//! outside any Git working tree, and never served to the public site.
use crate::ingest::Context;
use crate::registry::{self, Route};
use crate::store::{self, Loaded};
use inkcommons_graphometry::align::{self, Thresholds};
use inkcommons_graphometry::profile::{self, InputCounts, Options, Role, Sample, SampleMeta};
use inkcommons_recognizer::{CtcRecognizer, Ink};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Whose captures to read.
pub enum Selection {
    /// The maintainer's own captures (`own_captures`).
    Own,
    /// These capture ids, one writer's (the caller asserts it).
    Captures(Vec<String>),
}

/// One usable sample, owned.
pub struct Owned {
    /// Capture id and sample id, to show a real sample next to a preview.
    pub source: (String, String),
    pub ink: Ink,
    pub text: String,
    /// Character index per point, after [align_all], when accepted.
    pub letters: Option<Vec<Vec<u32>>>,
    pub meta: SampleMeta,
}

/// Samples kept and samples left out, by reason.
#[derive(Default)]
pub struct Collected {
    pub samples: Vec<Owned>,
    pub captures: usize,
    pub excluded: BTreeMap<String, usize>,
    /// Alignment outcomes: `ctc`, `stroke-gaps`, `failed`, `low_confidence`.
    pub alignment: BTreeMap<String, usize>,
}

fn count_key(value: &str) -> Option<String> {
    let ok = !value.is_empty()
        && value.len() <= 32
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    ok.then(|| value.to_string())
}

fn add(map: &mut BTreeMap<String, usize>, key: &str, n: usize) {
    if n > 0 {
        *map.entry(key.to_string()).or_default() += n;
    }
}

/// Training samples of one capture, and the others counted by reason.
fn from_capture(
    l: &Loaded,
    r: &registry::Registry,
    restricted: &BTreeSet<String>,
    out: &mut Collected,
) {
    let routes = registry::routes(r, l);
    let barred = restricted.contains(&l.sha256) || registry::register_refusal(l).is_some();
    let input = registry::corrected(r, &l.id, &l.sha256, "input")
        .map(|c| c.value.clone())
        .unwrap_or_else(|| l.capture.input.clone());
    for s in &l.capture.samples {
        let reason = match routes.get(&s.id) {
            None => Some("unrouted"),
            Some(c) => match c.route {
                Route::Train if barred => Some("restricted"),
                Route::Train => match registry::sealed(s) {
                    Some(place) if place.contains("test") => Some("test"),
                    Some(_) => Some("dev"),
                    None => None,
                },
                Route::Eval => Some(match c.split.as_deref() {
                    Some("test") => "test",
                    Some("dev") => "dev",
                    _ => "eval",
                }),
                Route::Exclude | Route::Clear => Some("unrouted"),
            },
        };
        if let Some(reason) = reason {
            add(&mut out.excluded, reason, 1);
            continue;
        }
        let Ok(ink) = l.ink(&s.id) else {
            add(&mut out.excluded, "unreadable", 1);
            continue;
        };
        let entry = l.entry(&s.id);
        let lang = entry
            .and_then(|e| e["lang"].as_str())
            .unwrap_or(&l.capture.language);
        let ruling = entry.and_then(|e| e["guides"]["ruling"].as_str());
        out.samples.push(Owned {
            source: (l.id.clone(), s.id.clone()),
            ink,
            text: s.text.clone(),
            letters: None,
            meta: SampleMeta {
                language: count_key(lang),
                script: Some("Latn".into()),
                input_method: count_key(&input),
                device: count_key(&l.capture.device),
                ruling: ruling.and_then(count_key),
                notice: None,
            },
        });
    }
}

/// Read the selected captures and keep their training samples.
pub fn collect(ctx: &Context, private_root: &Path, sel: &Selection) -> Result<Collected, String> {
    let r = registry::load(private_root)?;
    let restricted = crate::consent::restricted_shas(private_root)?;
    let ids: Vec<String> = match sel {
        Selection::Captures(ids) => ids.clone(),
        // Own captures that have a route; unrouted ones cannot train anyway.
        Selection::Own => registry::effective(&r)
            .into_keys()
            .map(|(capture, _)| capture)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
    };
    let mut out = Collected::default();
    for id in ids {
        let l = match store::open(ctx, &id) {
            Ok(l) => l,
            Err(e) if matches!(sel, Selection::Captures(_)) => return Err(format!("{id}: {e}")),
            Err(_) => continue,
        };
        if matches!(sel, Selection::Own) && !l.own {
            continue;
        }
        out.captures += 1;
        from_capture(&l, &r, &restricted, &mut out);
    }
    Ok(out)
}

/// Align the text of every collected (training) sample to its ink. Samples
/// whose alignment is rejected keep `letters: None`: they still count for
/// the measures that need no character, never for letters, joins or marks.
pub fn align_all(c: &mut Collected, model: &CtcRecognizer, thresholds: Thresholds) {
    for s in &mut c.samples {
        let outcome = match align::align(model, &s.ink, &s.text, thresholds) {
            Ok(a) => {
                s.letters = Some(a.letters);
                a.method.as_str()
            }
            Err(r) => r.as_str(),
        };
        add(&mut c.alignment, outcome, 1);
    }
}

/// Build the profile of the collected samples. Captures carry no truth spans:
/// without [align_all], letter, join and mark measures are unavailable.
pub fn build(c: &Collected, opts: &Options) -> Value {
    let samples: Vec<Sample> = c
        .samples
        .iter()
        .map(|s| Sample {
            ink: &s.ink,
            text: Some(&s.text),
            letters: s.letters.as_deref(),
            role: Role::Training,
            meta: s.meta.clone(),
        })
        .collect();
    let counts = InputCounts {
        files: c.captures,
        excluded: c.excluded.clone(),
        forced_alignment: c.samples.iter().any(|s| s.letters.is_some()),
    };
    profile::build(&samples, &counts, opts)
}

/// The Git working tree that contains `path` (or its parent), if any.
pub fn git_tree(path: &Path) -> Option<std::path::PathBuf> {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(path)
    };
    abs.ancestors()
        .skip(1)
        .find(|a| a.join(".git").exists())
        .map(Path::to_path_buf)
}

/// Write a private output: mode 600, replacing an earlier file.
pub fn write_private(path: &Path, bytes: &[u8], force: bool) -> Result<(), String> {
    if let Some(tree) = git_tree(path) {
        if !force {
            return Err(format!(
                "{} is inside the Git working tree {}: a style profile is personal data; \
                 write it to private storage, or pass --force",
                path.display(),
                tree.display()
            ));
        }
    }
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        if !dir.exists() {
            crate::util::private_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
    }
    crate::util::replace(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// Printed after every write.
pub const REMINDER: &str = "This style profile is personal data (ADR 0043): \
do not commit it, publish it, upload it or copy it to another machine.";

/// Writer id of the maintainer's own ink.
pub const OWN: &str = "own";

/// One writer the page can show, without any name or address.
#[derive(Clone, Debug)]
pub struct Writer {
    /// `own`, or the id of the writer's first consent register entry.
    pub id: String,
    pub own: bool,
    pub entries: usize,
    pub captures: Vec<String>,
    /// Why a profile is refused, if it is.
    pub refusal: Option<String>,
    /// Names a style preview must never write (credit name, address local
    /// part). Private: never sent to the page.
    pub names: Vec<String>,
}

/// The writers: the maintainer's own ink, then each contributor (consent
/// register entries grouped by sender address). `style_notices` lists the
/// notice versions whose purpose covers style profiles.
pub fn writers(
    ctx: &Context,
    private_root: &Path,
    style_notices: &[String],
) -> Result<Vec<Writer>, String> {
    let mut out = Vec::new();
    if !ctx.own_captures.is_empty() {
        out.push(Writer {
            id: OWN.into(),
            own: true,
            entries: 0,
            captures: Vec::new(),
            refusal: None,
            names: Vec::new(),
        });
    }
    let register = crate::consent::load(private_root)?;
    let mut groups: BTreeMap<String, Vec<&crate::consent::Entry>> = BTreeMap::new();
    let mut order = Vec::new();
    for e in &register.entries {
        let key = match &e.sender {
            Some(s) => s.trim().to_lowercase(),
            None => format!("entry:{}", e.id),
        };
        if !groups.contains_key(&key) {
            order.push(key.clone());
        }
        groups.entry(key).or_default().push(e);
    }
    for key in order {
        let entries = &groups[&key];
        let captures: Vec<String> = entries
            .iter()
            .flat_map(|e| e.captures.iter())
            .filter_map(|c| c.capture_id().map(str::to_string))
            .collect();
        let refusal = if entries
            .iter()
            .any(|e| e.erasure.is_some() || e.sender.is_none())
        {
            Some("erased or without a sender address: a writer cannot be identified".to_string())
        } else if entries.iter().any(|e| e.restricted) {
            Some("the writer withdrew training".into())
        } else if !entries.iter().all(|e| e.choices.training) {
            Some("the writer did not allow training".into())
        } else if !entries
            .iter()
            .all(|e| e.notice.as_ref().is_some_and(|n| style_notices.contains(n)))
        {
            Some(
                "the notice this writer accepted does not cover style profiles yet (ADR 0043, rule 7)"
                    .into(),
            )
        } else if captures.is_empty() {
            Some("no filed capture".into())
        } else {
            None
        };
        out.push(Writer {
            id: entries[0].id.clone(),
            own: false,
            entries: entries.len(),
            captures,
            refusal,
            names: entries
                .iter()
                .flat_map(|e| {
                    let local = e
                        .sender
                        .as_ref()
                        .and_then(|s| s.split('@').next().map(str::to_string));
                    e.choices.name.clone().into_iter().chain(local)
                })
                .collect(),
        });
    }
    Ok(out)
}

/// An allowed writer, or the reason for refusing it.
pub fn allowed(
    ctx: &Context,
    private_root: &Path,
    style_notices: &[String],
    id: &str,
) -> Result<Writer, String> {
    let w = writers(ctx, private_root, style_notices)?
        .into_iter()
        .find(|w| w.id == id)
        .ok_or("unknown writer")?;
    match &w.refusal {
        Some(r) => Err(format!("no style profile for this writer: {r}")),
        None => Ok(w),
    }
}

impl Writer {
    pub fn selection(&self) -> Selection {
        if self.own {
            Selection::Own
        } else {
            Selection::Captures(self.captures.clone())
        }
    }
}

/// The selection of an allowed writer, or the reason for refusing it.
pub fn selection(
    ctx: &Context,
    private_root: &Path,
    style_notices: &[String],
    id: &str,
) -> Result<Selection, String> {
    allowed(ctx, private_root, style_notices, id).map(|w| w.selection())
}

/// Where the page keeps a writer's profile: `graphometry/<id>.json` in the
/// private root (mode 700 folder, mode 600 file).
pub fn stored(private_root: &Path, id: &str) -> Option<std::path::PathBuf> {
    let ok = !id.is_empty()
        && id.len() <= 40
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    ok.then(|| private_root.join("graphometry").join(format!("{id}.json")))
}

/// Collect, align (when a model is given) and build one writer's profile.
/// Returns the profile and a summary of counts for the page.
pub fn compute(
    ctx: &Context,
    private_root: &Path,
    sel: &Selection,
    model: Option<&CtcRecognizer>,
    month: &str,
) -> Result<(Value, Value), String> {
    let mut collected = collect(ctx, private_root, sel)?;
    if collected.samples.is_empty() {
        return Err(format!(
            "no training-routed sample in {} capture(s)",
            collected.captures
        ));
    }
    if let Some(m) = model {
        align_all(&mut collected, m, Thresholds::default());
    }
    let opts = Options {
        created: month.into(),
        ..Options::default()
    };
    let profile = build(&collected, &opts);
    let summary = serde_json::json!({
        "captures": collected.captures,
        "samples": collected.samples.len(),
        "excluded": collected.excluded,
        "alignment": collected.alignment,
    });
    Ok((profile, summary))
}

/// Default line model of the alignment.
pub const DEFAULT_MODEL: &str = "m2.10-preview";

/// The CTC line model used to align texts to ink: a pinned bundle tag in the
/// model cache, or a directory (any value with a `/`) holding
/// `model.safetensors` and `model.alphabet.txt`.
pub fn alignment_model(cache: Option<&Path>, model: &str) -> Result<CtcRecognizer, String> {
    let dir = if model.contains('/') {
        std::path::PathBuf::from(model)
    } else {
        let cache = cache.ok_or("no [analysis] model_cache for the alignment model")?;
        crate::models::verify(cache, model)?.dir
    };
    let read =
        |f: &str| std::fs::read(dir.join(f)).map_err(|e| format!("{}: {e}", dir.join(f).display()));
    CtcRecognizer::from_bytes(&read("model.safetensors")?, &read("model.alphabet.txt")?)
        .map_err(|e| format!("{model}: {e}"))
}
