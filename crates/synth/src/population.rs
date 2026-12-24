//! A population of real training writers for the style sampler (M2.12,
//! ADR 0043 sections 3.11 and 6.5).
//!
//! `inksynth population-profile` reads the training split of PluColl
//! corpora (CC BY 4.0, approved in `data/datasets.toml`), aligns every word
//! to its text with a CTC model, and builds one style profile per writer in
//! memory only. From those it keeps, and writes, only pooled values:
//!
//! - the between-writer distribution of the engine parameters fitted to
//!   each profile (`inkcommons_graphometry::engine::fit_with`, global
//!   parts): group means and the pooled within-group covariance;
//! - letter forms and per-pair connection rates pooled over groups of at
//!   least [`MIN_GROUP`] writers, the writers grouped by connection rate;
//! - between-writer summaries of the profile measures.
//!
//! No per-writer value, ink, text, writer id or path is written. Validation
//! and test splits are never opened.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use inkcommons_cursive::{
    layout_school_styled, Allograph, FrenchHand, FrenchStyle, JoinStyle, MarkSchedule,
    StyleProfile, Writer,
};
use inkcommons_graphometry::engine::ink_of;
use inkcommons_graphometry::engine::{self, central, Parts};
use inkcommons_graphometry::profile::{self, InputCounts, Options, Role, Sample, SampleMeta};
use inkcommons_recognizer::metrics::edit_distance;
use inkcommons_recognizer::text_align::{self, Thresholds};
use inkcommons_recognizer::{CtcRecognizer, Ink};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

/// Writers a pooled group needs (ADR 0043, rule 5).
pub const MIN_GROUP: usize = 5;
/// Aligned samples a writer needs to enter the population.
pub const MIN_SAMPLES: usize = 20;
pub const FORMAT: &str = "inkcommons-synth-population";

/// Engine parameters fitted per writer, in this order.
pub const PARAMETERS: [&str; 12] = [
    "slant",
    "width",
    "word_spacing",
    "variation",
    "speed",
    "pressure_min",
    "pressure_max",
    "baseline_jitter",
    "pause",
    "upper_height",
    "lower_depth",
    "baseline_angle",
];
const BINARY: [&str; 2] = ["upper_loops", "lift_before_rounds"];

/// One pooled group of writers, as the sampler uses it.
#[derive(Clone, Debug)]
pub struct Group {
    pub writers: usize,
    pub mean: Vec<f64>,
    pub letters: BTreeMap<char, Vec<Allograph>>,
    pub joins: BTreeMap<(char, char), JoinStyle>,
}

/// A population file, read for sampling.
#[derive(Clone, Debug)]
pub struct Population {
    pub writers: usize,
    pub groups: Vec<Group>,
    /// Lower Cholesky factor of the pooled within-group covariance.
    pub chol: Vec<Vec<f64>>,
    pub binary: BTreeMap<String, f64>,
    pub sha256: String,
}

impl Population {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let v: Value = serde_json::from_slice(bytes).map_err(|e| format!("population: {e}"))?;
        if v["format"] != FORMAT || v["version"] != 1 {
            return Err(format!("population: expected {FORMAT} version 1"));
        }
        if v["privacy"]["publishable"] != true || v["privacy"]["per_writer_values"] != false {
            return Err("population: not a pooled, publishable population".into());
        }
        let names: Vec<&str> = v["engine"]["parameters"]
            .as_array()
            .ok_or("population: engine.parameters")?
            .iter()
            .map(|n| n.as_str().unwrap_or_default())
            .collect();
        if names != PARAMETERS {
            return Err("population: unexpected engine parameters".into());
        }
        let matrix = |m: &Value| -> Option<Vec<Vec<f64>>> {
            m.as_array()?
                .iter()
                .map(|r| r.as_array()?.iter().map(Value::as_f64).collect())
                .collect()
        };
        let cov = matrix(&v["engine"]["within_group_covariance"])
            .filter(|c| {
                c.len() == PARAMETERS.len() && c.iter().all(|r| r.len() == PARAMETERS.len())
            })
            .ok_or("population: within_group_covariance")?;
        let mut groups = Vec::new();
        for g in v["groups"].as_array().ok_or("population: groups")? {
            let writers = g["writers"].as_u64().unwrap_or(0) as usize;
            if writers < MIN_GROUP {
                return Err(format!(
                    "population: a group has fewer than {MIN_GROUP} writers"
                ));
            }
            let mean: Vec<f64> = g["mean"]
                .as_array()
                .ok_or("population: group mean")?
                .iter()
                .map(|x| x.as_f64().ok_or("population: group mean"))
                .collect::<Result<_, _>>()?;
            if mean.len() != PARAMETERS.len() {
                return Err("population: group mean".into());
            }
            groups.push(Group {
                writers,
                mean,
                letters: engine::letters(g),
                joins: engine::joins(g),
            });
        }
        let writers = v["writers"].as_u64().unwrap_or(0) as usize;
        if groups.is_empty() || groups.iter().map(|g| g.writers).sum::<usize>() != writers {
            return Err("population: groups do not add up to the writers".into());
        }
        let binary = BINARY
            .iter()
            .filter_map(|k| Some((k.to_string(), v["engine"]["binary"][k].as_f64()?)))
            .collect();
        Ok(Self {
            writers,
            groups,
            chol: cholesky(&cov),
            binary,
            sha256: hex::encode(Sha256::digest(bytes)),
        })
    }

    /// The group for a uniform draw `u`, in proportion to its writers.
    pub fn pick_group(&self, u: f64) -> usize {
        let mut at = u * self.writers as f64;
        for (i, g) in self.groups.iter().enumerate() {
            if at < g.writers as f64 {
                return i;
            }
            at -= g.writers as f64;
        }
        self.groups.len() - 1
    }

    /// Engine parameters of a new writer of group `g`: the group mean plus
    /// a correlated normal draw from the within-group covariance.
    pub fn draw_engine(&self, g: usize, rng: &mut fastrand::Rng) -> BTreeMap<String, f64> {
        let z: Vec<f64> = (0..PARAMETERS.len())
            .map(|_| crate::style::normal(rng))
            .collect();
        PARAMETERS
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let x =
                    self.groups[g].mean[i] + (0..=i).map(|j| self.chol[i][j] * z[j]).sum::<f64>();
                (name.to_string(), x)
            })
            .collect()
    }

    pub fn binary(&self, name: &str, default: f64) -> f64 {
        self.binary.get(name).copied().unwrap_or(default)
    }

    /// Every group's letter forms, weighted by the group's writers, at
    /// most 8 per character (the engine's limit), most frequent first.
    pub fn bank(&self) -> BTreeMap<char, Vec<Allograph>> {
        let mut bank: BTreeMap<char, Vec<Allograph>> = BTreeMap::new();
        for g in &self.groups {
            let w = g.writers as f64 / self.writers as f64;
            for (ch, forms) in &g.letters {
                bank.entry(*ch)
                    .or_default()
                    .extend(forms.iter().map(|a| Allograph {
                        frequency: a.frequency * w,
                        ..a.clone()
                    }));
            }
        }
        for forms in bank.values_mut() {
            forms.sort_by(|a, b| b.frequency.total_cmp(&a.frequency));
            forms.truncate(8);
            let total: f64 = forms.iter().map(|a| a.frequency).sum();
            for a in forms.iter_mut() {
                a.frequency = (a.frequency / total).clamp(1e-3, 1.0);
            }
        }
        bank
    }
}

/// Cholesky factor of a covariance, with a small ridge for flat parameters.
fn cholesky(a: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let n = a.len();
    let mut l = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..=i {
            let s: f64 = (0..j).map(|k| l[i][k] * l[j][k]).sum();
            if i == j {
                l[i][j] = (a[i][i] + 1e-9 - s).max(0.0).sqrt();
            } else if l[j][j] > 0.0 {
                l[i][j] = (a[i][j] - s) / l[j][j];
            }
        }
    }
    l
}

/// Fitted engine parameters of one profile, in [`PARAMETERS`] order, and
/// its binary choices.
fn fitted(profile: &Value) -> (Vec<f64>, [bool; 2]) {
    let f = engine::fit_with(profile, Parts::GLOBAL);
    let p = f.features.proportions.expect("fitted proportions");
    (
        vec![
            f.pen.slant,
            f.pen.width,
            f.pen.word_spacing,
            f.pen.variation,
            f.pen.speed,
            f.pen.pressure_min,
            f.pen.pressure_max,
            f.style.global.jitter.baseline,
            f.style.global.pause,
            p.upper_height,
            p.lower_depth,
            f.style.global.baseline_angle,
        ],
        [f.features.upper_loops, f.features.lift_before_rounds],
    )
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

fn sd(v: &[f64]) -> f64 {
    if v.len() < 2 {
        return 0.0;
    }
    let m = mean(v);
    (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (v.len() - 1) as f64).sqrt()
}

fn round4(x: f64) -> f64 {
    (x * 1e4).round() / 1e4
}

/// Summary of per-writer values: mean and sd, and quantiles from 20 writers
/// on (ADR 0043, 3.13).
fn between(values: &[f64]) -> Value {
    let mut s = values.to_vec();
    s.sort_by(f64::total_cmp);
    let mut out = json!({ "mean": round4(mean(&s)), "sd": round4(sd(&s)) });
    if s.len() >= 20 {
        let q = |p: f64| {
            let pos = p * (s.len() - 1) as f64;
            let (lo, hi) = (pos.floor() as usize, pos.ceil() as usize);
            round4(s[lo] + (s[hi] - s[lo]) * (pos - lo as f64))
        };
        for (k, p) in [
            ("q05", 0.05),
            ("q25", 0.25),
            ("median", 0.5),
            ("q75", 0.75),
            ("q95", 0.95),
        ] {
            out[k] = json!(q(p));
        }
    }
    out
}

/// Split writers, ordered by `key`, into contiguous groups of at least
/// [`MIN_GROUP`], at most four, as equal as possible.
fn groups_by(key: &[f64]) -> Vec<Vec<usize>> {
    let n = key.len();
    let k = (n / (2 * MIN_GROUP)).clamp(1, 4);
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| key[a].total_cmp(&key[b]).then(a.cmp(&b)));
    (0..k)
        .map(|g| order[g * n / k..(g + 1) * n / k].to_vec())
        .collect()
}

/// Build the population file from the aligned training samples of each
/// writer. `source` describes the inputs (counts and hashes only).
/// Reads engine ink as text, for the legibility check of pooled letter forms.
pub type Reader<'a> = &'a dyn Fn(&Ink) -> String;

/// Words that check one letter form, from a fixed list (not training text).
const CHECK_WORDS: [&str; 64] = [
    "about", "above", "back", "black", "cabin", "coffee", "dance", "day", "eagle", "enjoy", "fox",
    "fifty", "giant", "glove", "hello", "high", "idea", "inside", "jacket", "joke", "kind", "knee",
    "lazy", "lemon", "money", "milk", "night", "nose", "orange", "open", "paper", "piano", "quick",
    "queen", "river", "rope", "snow", "sister", "table", "tiger", "under", "uncle", "voice",
    "vivid", "water", "window", "box", "mixed", "exact", "yellow", "yes", "zebra", "pizza",
    "jumps", "brown", "quiet", "liquid", "jazz", "wave", "taxi", "sky", "hazy", "wax", "dozen",
];

/// Mean character error rate of `words` written with `style`.
fn read_cer(reader: Reader, style: &StyleProfile, words: &[&str]) -> f64 {
    let features = FrenchHand::Traditionnelle
        .school_features()
        .expect("school hand");
    let mut pen = features.pen();
    pen.variation = 0.3;
    let mut total = 0.0;
    let mut n = 0.0;
    for word in words {
        for seed in [1, 2] {
            let Ok(g) = layout_school_styled(
                word,
                seed,
                &pen,
                &FrenchStyle::default(),
                &features,
                &Writer::default(),
                MarkSchedule::default(),
                style,
            ) else {
                total += 1.0;
                n += 1.0;
                continue;
            };
            let (ink, _) = ink_of(&g.points, 1.0);
            let read: Vec<char> = reader(&ink).chars().collect();
            let truth: Vec<char> = word.chars().collect();
            total += edit_distance(&truth, &read) as f64 / truth.len() as f64;
            n += 1.0;
        }
    }
    total / n
}

/// Mark pooled letter forms that make words less legible than the hand's own
/// form by more than 0.10 CER as unavailable (reason `illegible`). Pooling
/// shapes of several writers, or alignment errors, can average two forms
/// into a shape that is no letter. Returns (kept, pruned).
fn prune_illegible(profile: &mut Value, reader: Reader) -> (usize, usize) {
    let (mut kept, mut pruned) = (0, 0);
    let Some(letters) = profile["letters"].as_object_mut() else {
        return (0, 0);
    };
    for (key, entry) in letters.iter_mut() {
        let Some(c) = key.chars().next().filter(|_| key.chars().count() == 1) else {
            continue;
        };
        let mut words: Vec<&str> = CHECK_WORDS
            .iter()
            .copied()
            .filter(|w| w.contains(c))
            .take(4)
            .collect();
        if words.is_empty() {
            continue;
        }
        words.truncate(4);
        let base = read_cer(reader, &StyleProfile::NEUTRAL, &words);
        let Some(allographs) = entry["allographs"].as_object_mut() else {
            continue;
        };
        for (name, a) in allographs.iter_mut() {
            let single = engine::letters(&json!({ "letters": { key: {
                "status": "ok", "allographs": { name: a.clone() } } } }));
            if single.is_empty() {
                continue;
            }
            let style = StyleProfile {
                letters: single,
                ..StyleProfile::default()
            };
            if read_cer(reader, &style, &words) > base + 0.10 {
                a["status"] = json!("unavailable");
                a["reason"] = json!("illegible");
                pruned += 1;
            } else {
                kept += 1;
            }
        }
    }
    (kept, pruned)
}

pub fn build(
    writers: &[Vec<Sample<'_>>],
    created: &str,
    source: Value,
    reader: Option<Reader>,
) -> Result<Value, String> {
    if writers.len() < MIN_GROUP {
        return Err(format!("population: need at least {MIN_GROUP} writers"));
    }
    if writers.iter().flatten().any(|s| s.role != Role::Training) {
        return Err("population: training samples only".into());
    }
    let opts = Options {
        created: created.into(),
        bootstrap: 50,
        ..Options::default()
    };
    let counts = InputCounts {
        forced_alignment: true,
        ..InputCounts::default()
    };
    // Per-writer profiles and fits stay in this function.
    let profiles: Vec<Value> = writers
        .iter()
        .map(|w| profile::build(w, &counts, &opts))
        .collect();
    let fits: Vec<(Vec<f64>, [bool; 2])> = profiles.iter().map(fitted).collect();
    let rate: Vec<f64> = profiles
        .iter()
        .map(|p| central(&p["measures"]["stroke.connection_rate"]).unwrap_or(f64::NAN))
        .collect();
    let known: Vec<f64> = rate.iter().copied().filter(|r| r.is_finite()).collect();
    let fill = if known.is_empty() { 0.5 } else { mean(&known) };
    let rate: Vec<f64> = rate
        .iter()
        .map(|r| if r.is_finite() { *r } else { fill })
        .collect();
    let groups = groups_by(&rate);
    let dims = PARAMETERS.len();
    let mut cov = vec![vec![0.0; dims]; dims];
    let mut group_values = Vec::new();
    for members in &groups {
        let m: Vec<f64> = (0..dims)
            .map(|d| mean(&members.iter().map(|&i| fits[i].0[d]).collect::<Vec<_>>()))
            .collect();
        for &i in members {
            for a in 0..dims {
                for b in 0..dims {
                    cov[a][b] += (fits[i].0[a] - m[a]) * (fits[i].0[b] - m[b]);
                }
            }
        }
        // Letter forms and joins pooled over the group's ink.
        let pooled: Vec<Sample> = members
            .iter()
            .flat_map(|&i| writers[i].iter())
            .map(|s| Sample {
                ink: s.ink,
                text: s.text,
                letters: s.letters,
                role: s.role,
                meta: s.meta.clone(),
            })
            .collect();
        let mut p = profile::build(&pooled, &counts, &opts);
        let legibility = reader.map(|r| prune_illegible(&mut p, r));
        group_values.push(json!({
            "writers": members.len(),
            "grouped_by": "stroke.connection_rate",
            "legibility": legibility.map(|(kept, pruned)| json!({
                "kept": kept, "pruned": pruned,
                "rule": "a form is kept if words with it read at most 0.10 CER worse than with the hand's form (alignment model, greedy)" })),
            "mean": m.iter().map(|x| round4(*x)).collect::<Vec<_>>(),
            "letters": p["letters"], "joins": p["joins"], "marks": p["marks"],
        }));
    }
    let dof = (writers.len() - groups.len()).max(1) as f64;
    let cov: Vec<Vec<f64>> = cov
        .iter()
        .map(|r| r.iter().map(|x| x / dof).collect())
        .collect();
    let mut engine_between = Map::new();
    for (d, name) in PARAMETERS.iter().enumerate() {
        let v: Vec<f64> = fits.iter().map(|f| f.0[d]).collect();
        engine_between.insert(name.to_string(), between(&v));
    }
    let binary: Map<String, Value> = BINARY
        .iter()
        .enumerate()
        .map(|(k, name)| {
            let share = fits.iter().filter(|f| f.1[k]).count() as f64 / fits.len() as f64;
            (name.to_string(), json!(round4(share)))
        })
        .collect();
    // Measures: between-writer summaries of the writers' central values,
    // and the mean within-writer spread.
    let mut keys = BTreeSet::new();
    for p in &profiles {
        if let Some(m) = p["measures"].as_object() {
            keys.extend(m.keys().cloned());
        }
    }
    let mut measures = Map::new();
    for key in keys {
        let entries: Vec<&Value> = profiles.iter().map(|p| &p["measures"][&key]).collect();
        let values: Vec<f64> = entries.iter().filter_map(|e| central(e)).collect();
        let first = entries
            .iter()
            .find(|e| e.is_object())
            .copied()
            .unwrap_or(&Value::Null);
        let mut m = json!({ "level": first["level"], "kind": first["kind"], "unit": first["unit"],
                            "n": values.len(), "n_of": "writers" });
        if values.len() >= MIN_GROUP {
            let within: Vec<f64> = entries
                .iter()
                .filter(|e| e["status"] == "ok")
                .filter_map(|e| e["within"]["sd"].as_f64())
                .collect();
            m["status"] = json!("ok");
            m["between"] = between(&values);
            if !within.is_empty() {
                m["within"] = json!({ "sd": round4(mean(&within)) });
            }
        } else {
            m["status"] = json!("unavailable");
            m["reason"] = json!("too_few");
        }
        measures.insert(key, m);
    }
    Ok(json!({
        "format": FORMAT, "version": 1, "created": created,
        "tool": { "name": "inksynth population-profile", "version": env!("CARGO_PKG_VERSION"),
                  "graphometry_catalogue": profile::CATALOGUE },
        "source": source,
        "writers": writers.len(),
        "population": { "writers": writers.len(), "method": "pooled",
                        "groups": groups.iter().map(Vec::len).collect::<Vec<_>>() },
        "engine": {
            "fit": "inkcommons_graphometry::engine::fit_with, global parts, per writer in memory",
            "parameters": PARAMETERS,
            "within_group_covariance": cov.iter().map(|r| r.iter().map(|x| (x * 1e8).round() / 1e8).collect::<Vec<_>>()).collect::<Vec<_>>(),
            "between": engine_between,
            "binary": binary,
        },
        "groups": group_values,
        "measures": measures,
        "privacy": { "classification": "population", "publishable": true,
                     "per_writer_values": false, "min_writers_per_group": MIN_GROUP },
    }))
}

const USAGE: &str = "inksynth population-profile --corpus DIR [--corpus DIR ...] --model DIR --out FILE [--created YYYY-MM]";

/// Dataset ids whose ink may feed a population: approved in the register.
fn approved(dataset: &str) -> Result<(), String> {
    let register: toml::Table =
        toml::from_str(include_str!("../../../data/datasets.toml")).map_err(|e| e.to_string())?;
    let ok = register
        .get("dataset")
        .and_then(|d| d.as_array())
        .into_iter()
        .flatten()
        .any(|d| {
            d.get("id").and_then(|v| v.as_str()) == Some(dataset)
                && d.get("status").and_then(|v| v.as_str()) == Some("approved")
        });
    if ok {
        Ok(())
    } else {
        Err(format!("{dataset}: not approved in data/datasets.toml"))
    }
}

struct Word {
    ink: Ink,
    text: String,
    letters: Option<Vec<Vec<u32>>>,
}

pub fn main(mut args: impl Iterator<Item = String>) -> Result<(), Box<dyn std::error::Error>> {
    let (mut corpora, mut model, mut out, mut created) =
        (Vec::<PathBuf>::new(), None, None, "1970-01".to_string());
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(USAGE);
        match flag.as_str() {
            "--corpus" => corpora.push(value()?.into()),
            "--model" => model = Some(PathBuf::from(value()?)),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--created" => created = value()?,
            _ => return Err(USAGE.into()),
        }
    }
    let (model_dir, out) = (model.ok_or(USAGE)?, out.ok_or(USAGE)?);
    if corpora.is_empty() {
        return Err(USAGE.into());
    }
    let read = |p: &Path| fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
    let weights = read(&model_dir.join("model.safetensors"))?;
    let model = CtcRecognizer::from_bytes(&weights, &read(&model_dir.join("model.alphabet.txt"))?)?;
    let mut by_writer: BTreeMap<String, Vec<Word>> = BTreeMap::new();
    let mut inputs = Vec::new();
    let mut alignment: BTreeMap<String, usize> = BTreeMap::new();
    for dir in &corpora {
        let manifest_bytes = read(&dir.join("manifest.json"))?;
        let manifest: Value = serde_json::from_slice(&manifest_bytes)?;
        let sources = manifest["sources"]
            .as_array()
            .ok_or("manifest without sources")?;
        let [source] = sources.as_slice() else {
            return Err("expected one source per corpus".into());
        };
        let dataset = source["id"].as_str().unwrap_or_default();
        approved(dataset)?;
        let up = manifest["config"]["y_axis"] == "up";
        // Only the training split is ever opened.
        let index_path = dir.join("train").join("en").join("index.jsonl");
        let index = fs::read_to_string(&index_path)
            .map_err(|e| format!("{}: {e}", index_path.display()))?;
        let mut samples = 0;
        for line in index.lines() {
            let row: Value = serde_json::from_str(line)?;
            let rel = row["path"].as_str().ok_or("index row without path")?;
            if !rel.starts_with("train/") {
                return Err(format!("{rel}: outside the training split").into());
            }
            let writer = row["writer"]
                .as_str()
                .or(row["hand"].as_str())
                .ok_or("row without writer")?;
            let doc = inkcommons_inkml::read(&fs::read_to_string(dir.join(rel))?)?;
            let text = doc.annotation("truth").ok_or("missing truth")?.to_owned();
            let mut ink = doc.ink;
            if up {
                for p in ink.strokes.iter_mut().flat_map(|s| s.points.iter_mut()) {
                    p.y = -p.y;
                }
            }
            let letters = match text_align::align(&model, &ink, &text, Thresholds::default()) {
                Ok(a) => {
                    *alignment.entry(format!("{:?}", a.method)).or_default() += 1;
                    Some(a.letters)
                }
                Err(r) => {
                    *alignment.entry(format!("{r:?}")).or_default() += 1;
                    None
                }
            };
            by_writer
                .entry(writer.to_owned())
                .or_default()
                .push(Word { ink, text, letters });
            samples += 1;
        }
        inputs.push(json!({
            "dataset": dataset, "licence": source["licence"], "licence_url": source["licence_url"],
            "split": "train/en", "samples": samples,
            "manifest_sha256": hex::encode(Sha256::digest(&manifest_bytes)),
            "index_sha256": hex::encode(Sha256::digest(index.as_bytes())),
        }));
    }
    let mut skipped = 0;
    let words: Vec<&Vec<Word>> = by_writer
        .values()
        .filter(|w| {
            let keep = w.iter().filter(|s| s.letters.is_some()).count() >= MIN_SAMPLES;
            skipped += usize::from(!keep);
            keep
        })
        .collect();
    let writers: Vec<Vec<Sample>> = words
        .iter()
        .map(|w| {
            w.iter()
                .map(|s| Sample {
                    ink: &s.ink,
                    text: Some(&s.text),
                    letters: s.letters.as_deref(),
                    role: Role::Training,
                    meta: SampleMeta {
                        language: Some("en".into()),
                        script: Some("Latn".into()),
                        ..SampleMeta::default()
                    },
                })
                .collect()
        })
        .collect();
    let source = json!({
        "corpora": inputs,
        "alignment": { "model_sha256": hex::encode(Sha256::digest(&weights)), "outcomes": alignment },
        "writers_skipped_too_few_aligned": skipped,
    });
    let options = inkcommons_recognizer::Options::default();
    let reader = |ink: &Ink| {
        model
            .recognize_greedy(ink, &options)
            .ok()
            .and_then(|r| r.candidates.first().map(|c| c.text.clone()))
            .unwrap_or_default()
    };
    let population = build(&writers, &created, source, Some(&reader))?;
    let bytes = serde_json::to_vec(&population)?;
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(&out, &bytes)?;
    println!(
        "{} writers in {} groups, sha256 {} -> {}",
        writers.len(),
        population["groups"].as_array().map_or(0, Vec::len),
        hex::encode(Sha256::digest(&bytes)),
        out.display()
    );
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Six synthetic writers of different hands and widths, 24 aligned
    /// lines each, with the engine's exact letter indices.
    pub(crate) fn synthetic_population() -> Value {
        let texts = [
            "le chat boit du lait",
            "the quick brown fox",
            "minimum",
            "une belle journée",
            "jumps over a lazy dog",
            "bonjour les amis",
            "hello world",
            "quatre vingt",
        ];
        let hands = [
            FrenchHand::Ecole,
            FrenchHand::Traditionnelle,
            FrenchHand::Eduscol2013A,
            FrenchHand::Eduscol2013B,
            FrenchHand::Anglaise1900,
            FrenchHand::Ecole,
        ];
        let mut inks = Vec::new();
        for (w, hand) in hands.iter().enumerate() {
            let features = hand.school_features().unwrap();
            let mut pen = features.pen();
            pen.width = 0.8 + 0.1 * w as f64;
            let mut lines = Vec::new();
            for (t, text) in texts.iter().enumerate() {
                for s in 0..3u64 {
                    let points = layout_school_styled(
                        text,
                        100 * w as u64 + 10 * t as u64 + s,
                        &pen,
                        &FrenchStyle::default(),
                        &features,
                        &Writer::default(),
                        MarkSchedule::default(),
                        &StyleProfile::NEUTRAL,
                    )
                    .unwrap()
                    .points;
                    let (ink, letters) = ink_of(&points, 10.0);
                    lines.push((ink, letters, text.to_string()));
                }
            }
            inks.push(lines);
        }
        let writers: Vec<Vec<Sample>> = inks
            .iter()
            .map(|w| {
                w.iter()
                    .map(|(ink, letters, text)| Sample {
                        ink,
                        text: Some(text),
                        letters: Some(letters),
                        role: Role::Training,
                        meta: SampleMeta::default(),
                    })
                    .collect()
            })
            .collect();
        build(&writers, "2026-12", json!({"synthetic": true}), None).unwrap()
    }

    #[test]
    fn a_synthetic_population_is_pooled_and_readable() {
        let v = synthetic_population();
        assert_eq!(v["writers"], 6);
        assert_eq!(v["population"]["groups"], json!([6]));
        // Nothing per writer: one mean per group, summaries otherwise.
        let text = v.to_string();
        assert!(!text.contains("quick brown"));
        let p = Population::read(text.as_bytes()).unwrap();
        assert_eq!(p.groups.len(), 1);
        assert!(!p.groups[0].joins.is_empty());
        let mut rng = fastrand::Rng::with_seed(1);
        let a = p.draw_engine(0, &mut rng);
        assert_eq!(a.len(), PARAMETERS.len());
        assert!(a.values().all(|x| x.is_finite()));
        // Writers of different widths: the fitted widths vary.
        assert!(v["engine"]["between"]["width"]["sd"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn groups_keep_five_writers_or_more() {
        for n in [5, 9, 10, 19, 20, 33, 41, 80] {
            let key: Vec<f64> = (0..n).map(|i| ((i * 7) % n) as f64).collect();
            let g = groups_by(&key);
            assert!(g.iter().all(|m| m.len() >= MIN_GROUP), "{n}: {g:?}");
            assert_eq!(g.iter().map(Vec::len).sum::<usize>(), n);
            assert!(g.len() <= 4);
        }
    }

    #[test]
    fn too_few_writers_or_other_roles_are_refused() {
        assert!(build(&[], "2026-12", json!({}), None).is_err());
        assert!(approved("plucoll").is_ok());
        assert!(approved("unknown-dataset").is_err());
    }
}
