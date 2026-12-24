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
    /// Contributor captures refused by the style gate, by reason (no sample read).
    pub refused: BTreeMap<String, usize>,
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

/// First notice version whose purpose covers style measurement.
pub const STYLE_NOTICE: (u32, u32) = (1, 2);

/// Whether a notice version (`1.2`, `1.10`, `2`) is at least [STYLE_NOTICE].
pub fn notice_covers(version: &str) -> bool {
    let mut parts = version.trim().split('.');
    let major = parts.next().and_then(|p| p.parse::<u32>().ok());
    let minor = match parts.next() {
        None => Some(0),
        Some(p) => p.parse::<u32>().ok(),
    };
    match (major, minor) {
        (Some(a), Some(b)) => (a, b) >= STYLE_NOTICE,
        _ => false,
    }
}

/// The notice whose text promised that the writer's signatures and names are
/// never generated in their style. Captures recorded under exactly this
/// version keep that promise (narrow refusal); later notices do not make it.
pub const NAMES_PROMISE_NOTICE: (u32, u32) = (1, 2);

/// Whether a notice version is exactly [NAMES_PROMISE_NOTICE] (`1.2`, `1.2.0`).
pub fn notice_promises_names(version: &str) -> bool {
    let parts: Vec<Option<u32>> = version.trim().split('.').map(|p| p.parse().ok()).collect();
    match parts.as_slice() {
        [Some(a), Some(b), rest @ ..] => {
            (*a, *b) == NAMES_PROMISE_NOTICE && rest.iter().all(|r| *r == Some(0))
        }
        _ => false,
    }
}

const NOTICE_REASON: &str =
    "recorded under a notice before 1.2, which does not cover style measurement";

/// Why one filed capture of a consent register entry may not be measured for
/// style, if it may not.
fn entry_refusal(e: &crate::consent::Entry, f: &crate::consent::Filed) -> Option<&'static str> {
    if e.erasure.is_some() {
        Some("erased")
    } else if e.restricted {
        Some("the writer withdrew training")
    } else if !e.choices.training || !f.training {
        Some("training not allowed")
    } else if !e.notice.as_deref().is_some_and(notice_covers) {
        Some(NOTICE_REASON)
    } else {
        None
    }
}

/// The style gate of one capture (ADR 0043, rule 7): the maintainer's own
/// captures pass; a contributor's capture needs a consent register entry
/// with notice 1.2 or later and training allowed.
pub fn capture_gate(register: &crate::consent::Register, l: &Loaded) -> Result<(), &'static str> {
    if l.own {
        return Ok(());
    }
    let mut reason = "no consent register entry";
    for e in &register.entries {
        for f in &e.captures {
            if f.sha256 != l.sha256 && f.capture_id() != Some(l.id.as_str()) {
                continue;
            }
            match entry_refusal(e, f) {
                None => return Ok(()),
                Some(r) => reason = r,
            }
        }
    }
    Err(reason)
}

/// Read the selected captures and keep their training samples.
pub fn collect(ctx: &Context, private_root: &Path, sel: &Selection) -> Result<Collected, String> {
    let r = registry::load(private_root)?;
    let register = crate::consent::load(private_root)?;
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
        // Contributors: only captures recorded under a notice covering style
        // measurement, with training allowed (the maintainer's own are exempt).
        if let Err(reason) = capture_gate(&register, &l) {
            add(&mut out.refused, reason, 1);
            add(&mut out.excluded, "restricted", l.capture.samples.len());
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
    /// Some of the writer's measured captures were recorded under notice 1.2,
    /// which promised that their names and signatures are never generated:
    /// test generation refuses them (narrow refusal). False for the
    /// maintainer's own ink and for writers under later notices only.
    pub protected: bool,
}

/// The writers: the maintainer's own ink, then each contributor (consent
/// register entries grouped by sender address). A contributor's captures are
/// those that pass the style gate (notice 1.2 or later, training allowed).
pub fn writers(ctx: &Context, private_root: &Path) -> Result<Vec<Writer>, String> {
    let mut out = Vec::new();
    if !ctx.own_captures.is_empty() {
        out.push(Writer {
            id: OWN.into(),
            own: true,
            entries: 0,
            captures: Vec::new(),
            refusal: None,
            names: Vec::new(),
            protected: false,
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
        let mut captures = Vec::new();
        let mut reasons: Vec<&str> = Vec::new();
        let mut protected = false;
        for e in entries {
            for f in &e.captures {
                match entry_refusal(e, f) {
                    None => {
                        captures.extend(f.capture_id().map(str::to_string));
                        protected |= e.notice.as_deref().is_some_and(notice_promises_names);
                    }
                    Some(r) => reasons.push(r),
                }
            }
        }
        let refusal = if entries.iter().any(|e| e.sender.is_none()) {
            Some("erased or without a sender address: a writer cannot be identified".to_string())
        } else if !captures.is_empty() {
            None
        } else if let Some(r) = reasons.first() {
            // The notice reason first: it is the one a new consent can lift.
            let r = if reasons.contains(&NOTICE_REASON) {
                NOTICE_REASON
            } else {
                r
            };
            Some(format!("no capture may be measured for style: {r}"))
        } else {
            Some("no filed capture".into())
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
            protected,
        });
    }
    Ok(out)
}

/// An allowed writer, or the reason for refusing it.
pub fn allowed(ctx: &Context, private_root: &Path, id: &str) -> Result<Writer, String> {
    let w = writers(ctx, private_root)?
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
pub fn selection(ctx: &Context, private_root: &Path, id: &str) -> Result<Selection, String> {
    allowed(ctx, private_root, id).map(|w| w.selection())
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
            "no training-routed sample in {} capture(s); captures refused: {}",
            collected.captures,
            if collected.refused.is_empty() {
                "none".to_string()
            } else {
                collected
                    .refused
                    .iter()
                    .map(|(r, n)| format!("{n} ({r})"))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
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
        "refused": collected.refused,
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
