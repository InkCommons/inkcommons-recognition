//! Population style profile of a set of writers, built in memory from their
//! stored individual profiles (ADR 0043, section 3.11).
//!
//! Every summary gets `within`, the pooled within-writer spread, and
//! `between`, the distribution of the per-writer values; every shape model
//! gets the pooled within-writer modes and a `between` model of the
//! per-writer mean shapes. No per-writer value is stored in the result.
//!
//! A set below [MIN_WRITERS] writers is only a preview for the private page:
//! it is never exported (see [export]) and never written to disk. An element
//! is `ok` only when at least [MIN_WRITERS] writers measured it well enough;
//! the export keeps only the status of the other elements.
use crate::style::STYLE_VERSION;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Fewest writers in an exported population, and in an `ok` element.
pub const MIN_WRITERS: usize = 5;
/// Bootstrap draws over writers for the interval of a pooled mean.
const BOOTSTRAP: usize = 500;
const SEED: u64 = 1;
/// Modes kept per shape model.
const MODES: usize = 4;
/// Between-writer quantiles need this many writers (ADR 0043, 3.13).
const MIN_N_QUANTILES: usize = 20;
/// Between-writer shape modes need this many writers.
const MIN_N_MODES: usize = 10;
/// Groups of summaries pooled key by key.
const GROUPS: [&str; 5] = ["layout", "kinematics", "pressure", "tilt", "math"];

/// A pooled population, with what the page needs beside the profile.
pub struct Pooled {
    /// The population profile (`scope: population`).
    pub profile: Value,
    /// Number of writers behind each element, by path (`measures/word.slant`,
    /// `joins/on`, `letters/a`, `kinematics/pauses/within_words`).
    pub writers: BTreeMap<String, usize>,
    /// Per-writer means of each continuous summary, by path. Kept in memory for
    /// [compare] only; never serialised.
    values: BTreeMap<String, Vec<f64>>,
}

// ---------------------------------------------------------------------------
// Numbers.

fn round4(x: f64) -> f64 {
    (x * 1e4).round() / 1e4
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len().max(1) as f64
}

fn sd(v: &[f64]) -> f64 {
    if v.len() < 2 {
        return 0.0;
    }
    let m = mean(v);
    (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (v.len() - 1) as f64).sqrt()
}

fn quantile(sorted: &[f64], q: f64) -> f64 {
    let pos = q * (sorted.len() - 1) as f64;
    let (lo, hi) = (pos.floor() as usize, pos.ceil() as usize);
    sorted[lo] + (sorted[hi] - sorted[lo]) * (pos - lo as f64)
}

/// A seeded generator per path, so that a pooled value does not depend on the
/// order in which paths are visited.
struct Rng(u64);

impl Rng {
    fn for_path(path: &str) -> Self {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ SEED;
        for b in path.bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
        Rng(h | 1)
    }
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}

fn count(v: &Value) -> usize {
    v["n"].as_u64().unwrap_or(0) as usize
}

fn is_ok(v: &Value) -> bool {
    v["status"] == "ok"
}

fn status(writers: usize) -> (&'static str, Option<&'static str>) {
    if writers >= MIN_WRITERS {
        ("ok", None)
    } else if writers == 0 {
        ("low_n", Some("too_few"))
    } else {
        ("low_n", Some("too_few_writers"))
    }
}

fn set_status(v: &mut Value, writers: usize) {
    let (s, reason) = status(writers);
    v["status"] = json!(s);
    if let Some(r) = reason {
        v["reason"] = json!(r);
    }
}

/// The most frequent `reason` among the writers' elements.
fn common_reason(items: &[&Value]) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for v in items {
        if let Some(r) = v["reason"].as_str() {
            *counts.entry(r).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .map_or("too_few".into(), |(r, _)| r.to_string())
}

// ---------------------------------------------------------------------------
// Summaries.

/// Pool one summary over the writers that have it. Returns the pooled
/// summary, the number of contributing writers and their means (continuous
/// summaries only).
fn pool_summary(path: &str, items: &[&Value]) -> (Value, usize, Vec<f64>) {
    let template = items.first().copied().unwrap_or(&Value::Null);
    let mut out = Map::new();
    for key in ["level", "kind", "unit", "n_of"] {
        if let Some(v) = items.iter().find_map(|i| i.get(key)) {
            out.insert(key.into(), v.clone());
        }
    }
    let coverage = template.get("coverage").map(|_| {
        // Writers without the measure count as zero coverage.
        round4(mean(
            &items
                .iter()
                .map(|i| num(&i["coverage"]).unwrap_or(0.0))
                .collect::<Vec<_>>(),
        ))
    });
    let ok: Vec<&Value> = items
        .iter()
        .copied()
        .filter(|i| is_ok(i) && i["within"].is_object())
        .collect();
    if ok.is_empty() {
        out.insert("n".into(), json!(0));
        out.insert("status".into(), json!("unavailable"));
        out.insert("reason".into(), json!(common_reason(items)));
        if coverage.is_some() {
            out.insert("coverage".into(), json!(0.0));
        }
        return (Value::Object(out), 0, Vec::new());
    }
    let w = ok.len();
    let n: usize = ok.iter().map(|i| count(i)).sum();
    let mut v = Value::Object(out);
    v["n"] = json!(n);
    if let Some(c) = coverage {
        v["coverage"] = json!(c);
    }
    set_status(&mut v, w);
    let mut means = Vec::new();
    if ok.iter().all(|i| i["within"]["frequencies"].is_object()) {
        // Categorical: n-weighted frequencies within, mean frequencies between.
        let keys: BTreeSet<&String> = ok
            .iter()
            .flat_map(|i| i["within"]["frequencies"].as_object().unwrap().keys())
            .collect();
        let (mut within, mut between) = (Map::new(), Map::new());
        for k in keys {
            let f: Vec<f64> = ok
                .iter()
                .map(|i| num(&i["within"]["frequencies"][k]).unwrap_or(0.0))
                .collect();
            let weights: Vec<f64> = ok.iter().map(|i| count(i) as f64).collect();
            let total: f64 = weights.iter().sum();
            let pooled = if total > 0.0 {
                f.iter().zip(&weights).map(|(a, b)| a * b).sum::<f64>() / total
            } else {
                mean(&f)
            };
            within.insert(k.clone(), json!(round4(pooled)));
            between.insert(k.clone(), json!(round4(mean(&f))));
        }
        v["within"] = json!({ "frequencies": within });
        v["between"] = json!({ "frequencies": between });
    } else if ok
        .iter()
        .all(|i| num(&i["within"]["mean_direction"]).is_some())
    {
        // Circular: resultant of the writers' directions.
        let (mut sx, mut sy, mut bx, mut by, mut total) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for i in &ok {
            let a = num(&i["within"]["mean_direction"]).unwrap().to_radians();
            let r = num(&i["within"]["resultant_length"]).unwrap_or(0.0);
            let k = count(i) as f64;
            sx += k * r * a.cos();
            sy += k * r * a.sin();
            total += k;
            bx += a.cos();
            by += a.sin();
        }
        let dir = |x: f64, y: f64| round4(y.atan2(x).to_degrees());
        v["within"] = json!({ "mean_direction": dir(sx, sy),
            "resultant_length": round4(((sx * sx + sy * sy).sqrt() / total.max(1.0)).min(1.0)) });
        v["between"] = json!({ "mean_direction": dir(bx, by),
            "resultant_length": round4(((bx * bx + by * by).sqrt() / w as f64).min(1.0)) });
    } else {
        // Continuous: n-weighted grand mean and pooled sd within, the
        // distribution of the writers' means between.
        let rows: Vec<(f64, f64, f64)> = ok
            .iter()
            .filter_map(|i| {
                Some((
                    num(&i["within"]["mean"])?,
                    num(&i["within"]["sd"]).unwrap_or(0.0),
                    count(i) as f64,
                ))
            })
            .collect();
        means = rows.iter().map(|r| r.0).collect();
        let grand = |rows: &[&(f64, f64, f64)]| {
            let total: f64 = rows.iter().map(|r| r.2).sum();
            if total > 0.0 {
                rows.iter().map(|r| r.0 * r.2).sum::<f64>() / total
            } else {
                mean(&rows.iter().map(|r| r.0).collect::<Vec<_>>())
            }
        };
        let all: Vec<&(f64, f64, f64)> = rows.iter().collect();
        let dof: f64 = rows.iter().map(|r| (r.2 - 1.0).max(0.0)).sum();
        let pooled_sd = if dof > 0.0 {
            (rows
                .iter()
                .map(|r| (r.2 - 1.0).max(0.0) * r.1 * r.1)
                .sum::<f64>()
                / dof)
                .sqrt()
        } else {
            0.0
        };
        v["within"] = json!({ "mean": round4(grand(&all)), "sd": round4(pooled_sd) });
        let mut between = json!({ "mean": round4(mean(&means)), "sd": round4(sd(&means)) });
        if means.len() >= MIN_N_QUANTILES {
            let mut sorted = means.clone();
            sorted.sort_by(f64::total_cmp);
            for (k, q) in [
                ("q05", 0.05),
                ("q25", 0.25),
                ("median", 0.5),
                ("q75", 0.75),
                ("q95", 0.95),
            ] {
                between[k] = json!(round4(quantile(&sorted, q)));
            }
        }
        v["between"] = between;
        if rows.len() >= 2 {
            let mut rng = Rng::for_path(path);
            let mut boot: Vec<f64> = (0..BOOTSTRAP)
                .map(|_| {
                    let draw: Vec<&(f64, f64, f64)> = (0..rows.len())
                        .map(|_| &rows[rng.below(rows.len())])
                        .collect();
                    grand(&draw)
                })
                .collect();
            boot.sort_by(f64::total_cmp);
            v["estimate"] = json!({
                "mean_ci95": [round4(quantile(&boot, 0.025)), round4(quantile(&boot, 0.975))],
                "method": "bootstrap over writers",
            });
        }
    }
    (v, w, means)
}

// ---------------------------------------------------------------------------
// Shapes.

/// Leading eigenvectors of a symmetric matrix, by power iteration with
/// deflation: (eigenvalue, unit vector), largest first.
fn eigen(m: &[Vec<f64>], k: usize) -> Vec<(f64, Vec<f64>)> {
    let dim = m.len();
    let mut out: Vec<(f64, Vec<f64>)> = Vec::new();
    for j in 0..k.min(dim) {
        let mut v: Vec<f64> = (0..dim)
            .map(|d| ((d * 7 + j * 13) % 11) as f64 - 5.0)
            .collect();
        let mut lambda = 0.0;
        for _ in 0..300 {
            for (_, b) in &out {
                let dot: f64 = v.iter().zip(b).map(|(a, c)| a * c).sum();
                v.iter_mut().zip(b).for_each(|(a, c)| *a -= dot * c);
            }
            let w: Vec<f64> = m
                .iter()
                .map(|row| row.iter().zip(&v).map(|(a, b)| a * b).sum())
                .collect();
            let norm = w.iter().map(|x| x * x).sum::<f64>().sqrt();
            if norm < 1e-15 {
                lambda = 0.0;
                break;
            }
            lambda = norm;
            let next: Vec<f64> = w.into_iter().map(|x| x / norm).collect();
            let change: f64 = next.iter().zip(&v).map(|(a, b)| (a - b).abs()).sum();
            v = next;
            if change < 1e-10 {
                break;
            }
        }
        if lambda <= 1e-12 {
            break;
        }
        out.push((lambda, v));
    }
    out
}

fn points(flat: &[f64]) -> Value {
    json!(flat
        .chunks(2)
        .map(|c| json!([round4(c[0]), round4(c[1])]))
        .collect::<Vec<_>>())
}

fn flat_points(v: &Value) -> Option<Vec<f64>> {
    v.as_array()?
        .iter()
        .map(|p| Some([num(&p[0])?, num(&p[1])?]))
        .collect::<Option<Vec<_>>>()
        .map(|ps| ps.concat())
}

/// A shape model from a mean and a covariance.
fn shape_model(mu: &[f64], cov: &[Vec<f64>], modes: usize) -> Value {
    let dim = mu.len();
    let trace: f64 = (0..dim).map(|d| cov[d][d]).sum();
    let eig = eigen(cov, modes);
    let explained: f64 = eig.iter().map(|e| e.0).sum();
    let mut out = json!({
        "points": dim / 2, "parameterisation": "arc_length", "mean": points(mu),
        "residual_sd": round4(((trace - explained).max(0.0) / dim as f64).sqrt()),
    });
    if !eig.is_empty() {
        out["modes"] = json!(eig
            .iter()
            .map(|(l, v)| json!({ "variance": round4(*l), "vector": points(v) }))
            .collect::<Vec<_>>());
    }
    out
}

/// Pool the shape models of the writers: pooled within-writer modes, and a
/// between-writer model of the per-writer mean shapes.
fn pool_shape(items: &[&Value]) -> Option<Value> {
    let ok: Vec<(Vec<f64>, &Value)> = items
        .iter()
        .filter(|s| is_ok(s))
        .filter_map(|s| Some((flat_points(&s["mean"])?, *s)))
        .collect();
    let dim = ok.first()?.0.len();
    let ok: Vec<(Vec<f64>, &Value)> = ok
        .into_iter()
        .filter(|(m, _)| m.len() == dim && dim > 0)
        .collect();
    let w = ok.len();
    if w == 0 {
        return None;
    }
    let mut mu = vec![0.0; dim];
    let mut cov = vec![vec![0.0; dim]; dim];
    let (mut total, mut dof) = (0.0, 0.0);
    for (m, s) in &ok {
        let n = count(s).max(1) as f64;
        mu.iter_mut().zip(m).for_each(|(a, b)| *a += n * b);
        total += n;
        let weight = (n - 1.0).max(0.0);
        dof += weight;
        let r = num(&s["residual_sd"]).unwrap_or(0.0);
        for (d, row) in cov.iter_mut().enumerate() {
            row[d] += weight * r * r;
        }
        for mode in s["modes"].as_array().into_iter().flatten() {
            let var = num(&mode["variance"]).unwrap_or(0.0);
            let Some(v) = flat_points(&mode["vector"]).filter(|v| v.len() == dim) else {
                continue;
            };
            for a in 0..dim {
                for b in 0..dim {
                    cov[a][b] += weight * var * v[a] * v[b];
                }
            }
        }
    }
    mu.iter_mut().for_each(|x| *x /= total);
    if dof > 0.0 {
        cov.iter_mut().flatten().for_each(|x| *x /= dof);
    }
    let mut out = shape_model(&mu, &cov, MODES);
    out["n"] = json!(ok.iter().map(|(_, s)| count(s)).sum::<usize>());
    out["n_of"] = json!("instances");
    set_status(&mut out, w);
    // Between writers: the distribution of the per-writer mean shapes.
    let means: Vec<&Vec<f64>> = ok.iter().map(|(m, _)| m).collect();
    let bmu: Vec<f64> = (0..dim)
        .map(|d| means.iter().map(|m| m[d]).sum::<f64>() / w as f64)
        .collect();
    let mut bcov = vec![vec![0.0; dim]; dim];
    if w >= 2 {
        for m in &means {
            for a in 0..dim {
                for b in 0..dim {
                    bcov[a][b] += (m[a] - bmu[a]) * (m[b] - bmu[b]) / (w - 1) as f64;
                }
            }
        }
    }
    let modes = if w >= MIN_N_MODES { MODES } else { 0 };
    let mut between = shape_model(&bmu, &bcov, modes);
    between["n"] = json!(w);
    set_status(&mut between, w);
    out["between"] = between;
    Some(out)
}

// ---------------------------------------------------------------------------
// Sections.

/// The summaries of a group, by path below it, skipping curves and shapes.
fn group_summaries<'a>(v: &'a Value, path: &str, out: &mut Vec<(String, &'a Value)>) {
    let Some(obj) = v.as_object() else { return };
    for (k, x) in obj {
        if !x.is_object() {
            continue;
        }
        let p = format!("{path}/{k}");
        if x.get("points").is_some() || x["mean"].is_array() {
            continue;
        }
        if x.get("status").is_some() {
            out.push((p, x));
        } else {
            group_summaries(x, &p, out);
        }
    }
}

/// Set `value` at a `/` path of object keys below `root`.
fn set_path(root: &mut Value, path: &str, value: Value) {
    let mut at = root;
    let mut parts = path.split('/').peekable();
    while let Some(part) = parts.next() {
        if !at.is_object() {
            *at = json!({});
        }
        if parts.peek().is_none() {
            at[part] = value;
            return;
        }
        if at.get(part).is_none() {
            at[part] = json!({});
        }
        at = &mut at[part];
    }
}

fn get_path<'a>(root: &'a Value, path: &str) -> &'a Value {
    path.split('/').fold(root, |at, part| &at[part])
}

struct Builder<'a> {
    profiles: &'a [&'a Value],
    writers: BTreeMap<String, usize>,
    values: BTreeMap<String, Vec<f64>>,
}

impl<'a> Builder<'a> {
    /// Pool the summary at `path` (a `/` path from the profile root).
    fn summary(&mut self, path: &str) -> Value {
        let items: Vec<&Value> = self
            .profiles
            .iter()
            .map(|p| get_path(p, path))
            .filter(|v| v.is_object())
            .collect();
        let (v, w, means) = pool_summary(path, &items);
        self.writers.insert(path.to_string(), w);
        if !means.is_empty() {
            self.values.insert(path.to_string(), means);
        }
        v
    }

    fn keys(&self, section: &str) -> BTreeSet<String> {
        self.profiles
            .iter()
            .filter_map(|p| p[section].as_object())
            .flat_map(|o| o.keys().cloned())
            .collect()
    }

    fn entries(&self, section: &str, key: &str) -> Vec<&'a Value> {
        self.profiles
            .iter()
            .map(|p| &p[section][key])
            .filter(|v| v.is_object())
            .collect()
    }

    fn measures(&mut self) -> Value {
        let mut out = Map::new();
        for k in self.keys("measures") {
            out.insert(k.clone(), self.summary(&format!("measures/{k}")));
        }
        Value::Object(out)
    }

    fn group(&mut self, section: &str) -> Value {
        let mut paths = BTreeSet::new();
        for p in self.profiles {
            let mut found = Vec::new();
            group_summaries(&p[section], section, &mut found);
            paths.extend(found.into_iter().map(|(path, _)| path));
        }
        // A writer without a channel has `pauses: unavailable` where another
        // has `pauses: { within_words, between_words }`: keep the deeper paths.
        let deeper: BTreeSet<String> = paths
            .iter()
            .filter(|p| paths.iter().any(|q| q.starts_with(&format!("{p}/"))))
            .cloned()
            .collect();
        let mut out = json!({});
        for path in paths.difference(&deeper) {
            let v = self.summary(path);
            let below = path.split_once('/').map_or("", |(_, rest)| rest);
            set_path(&mut out, below, v);
        }
        out
    }

    fn joins(&mut self) -> Value {
        let mut out = Map::new();
        for key in self.keys("joins") {
            let entries = self.entries("joins", &key);
            let ok: Vec<&Value> = entries.iter().copied().filter(|e| is_ok(e)).collect();
            let w = ok.len();
            let mut entry = json!({
                "n": ok.iter().map(|e| count(e)).sum::<usize>(), "n_of": "boundaries",
            });
            set_status(&mut entry, w);
            for part in ["p_connect", "exit_height", "entry_height", "gap"] {
                if entries.iter().any(|e| e[part].is_object()) {
                    entry[part] = self.summary(&format!("joins/{key}/{part}"));
                }
            }
            if w < MIN_WRITERS {
                if let Some(from) = entries.iter().find_map(|e| e["fallback"].get("from")) {
                    entry["fallback"] = json!({ "from": from, "reason": "too_few" });
                }
            }
            self.writers.insert(format!("joins/{key}"), w);
            out.insert(key, entry);
        }
        Value::Object(out)
    }

    fn marks(&mut self) -> Value {
        let mut out = Map::new();
        for key in self.keys("marks") {
            let entries = self.entries("marks", &key);
            let ok: Vec<&Value> = entries.iter().copied().filter(|e| is_ok(e)).collect();
            let w = ok.len();
            self.writers.insert(format!("marks/{key}"), w);
            if w == 0 {
                out.insert(
                    key,
                    json!({ "n": 0, "n_of": "marks", "status": "unavailable",
                            "reason": common_reason(&entries) }),
                );
                continue;
            }
            let mut entry = json!({
                "n": ok.iter().map(|e| count(e)).sum::<usize>(), "n_of": "marks",
            });
            set_status(&mut entry, w);
            let shapes: Vec<&Value> = ok.iter().map(|e| &e["shape"]).collect();
            if let Some(s) = pool_shape(&shapes) {
                entry["shape"] = s;
            }
            entry["position"] = json!({
                "dx": self.summary(&format!("marks/{key}/position/dx")),
                "dy": self.summary(&format!("marks/{key}/position/dy")),
            });
            if entries.iter().any(|e| e["timing"].is_object()) {
                entry["timing"] = self.summary(&format!("marks/{key}/timing"));
            }
            out.insert(key, entry);
        }
        Value::Object(out)
    }

    /// Per character: each writer's most frequent well-measured allograph,
    /// for the writers whose allograph has the most common stroke count.
    fn letters(&mut self) -> Value {
        let mut out = Map::new();
        for key in self.keys("letters") {
            let entries = self.entries("letters", &key);
            let class = entries.iter().find_map(|e| e["class"].as_str());
            let mut picked: Vec<(&Value, &Vec<Value>, usize)> = Vec::new();
            for e in entries.iter().filter(|e| is_ok(e)) {
                let best = e["allographs"]
                    .as_object()
                    .into_iter()
                    .flat_map(|o| o.values())
                    .filter(|a| is_ok(a))
                    .filter_map(|a| {
                        let strokes = a["strokes"].as_array()?;
                        (!strokes.is_empty() && strokes.iter().all(|s| is_ok(&s["shape"])))
                            .then_some((a, strokes))
                    })
                    .max_by_key(|(a, _)| count(a));
                if let Some((a, strokes)) = best {
                    picked.push((a, strokes, count(e)));
                }
            }
            let mut by_count: BTreeMap<usize, usize> = BTreeMap::new();
            for (_, s, _) in &picked {
                *by_count.entry(s.len()).or_default() += 1;
            }
            let modal = by_count
                .iter()
                .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
                .map(|(k, _)| *k);
            let group: Vec<&(&Value, &Vec<Value>, usize)> = picked
                .iter()
                .filter(|(_, s, _)| Some(s.len()) == modal)
                .collect();
            let w = group.len();
            self.writers.insert(format!("letters/{key}"), w);
            let mut entry = json!({
                "n": entries.iter().map(|e| count(e)).sum::<usize>(), "n_of": "letters",
            });
            set_status(&mut entry, w);
            if let Some(c) = class {
                entry["class"] = json!(c);
            }
            if w == 0 {
                if let Some(c) = class {
                    entry["fallback"] =
                        json!({ "from": format!("class:{c}"), "reason": "too_few" });
                }
                out.insert(key, entry);
                continue;
            }
            let instances: usize = group.iter().map(|(a, _, _)| count(a)).sum();
            let letters: usize = group.iter().map(|(_, _, n)| n).sum();
            let strokes: Vec<Value> = (0..modal.unwrap_or(0))
                .filter_map(|i| {
                    let shapes: Vec<&Value> =
                        group.iter().map(|(_, s, _)| &s[i]["shape"]).collect();
                    pool_shape(&shapes).map(|s| json!({ "shape": s }))
                })
                .collect();
            let mut allograph = json!({
                "n": instances, "n_of": "instances",
                "frequency": round4(instances as f64 / letters.max(1) as f64),
                "assignment": "cluster",
                "cluster_method": "per-writer most frequent allograph, modal stroke count",
                "strokes": strokes,
            });
            set_status(&mut allograph, w);
            entry["allographs"] = json!({ "pooled": allograph });
            out.insert(key, entry);
        }
        Value::Object(out)
    }
}

fn add_counts(target: &mut Map<String, Value>, from: &Value) {
    for (k, v) in from.as_object().into_iter().flatten() {
        let n = v.as_u64().unwrap_or(0) + target.get(k).and_then(Value::as_u64).unwrap_or(0);
        target.insert(k.clone(), json!(n));
    }
}

/// Whether a stored profile was measured with the current definitions
/// ([`STYLE_VERSION`]); an older one must be recomputed before it is pooled
/// or compared.
pub fn current_definitions(profile: &Value) -> bool {
    profile["tool"]["parameters"]["style_definitions"].as_u64() == Some(u64::from(STYLE_VERSION))
}

/// Pool the stored individual profiles of a set of writers. Refuses anything
/// that is not an individual v1 profile, mixed catalogues, and profiles of
/// other measure definitions than the current ones.
pub fn pool(profiles: &[&Value], created: &str) -> Result<Pooled, String> {
    if profiles.is_empty() {
        return Err("no writer".into());
    }
    for p in profiles {
        if p["format"] != "inkcommons-style-profile" || p["version"] != 1 {
            return Err("not a version 1 style profile".into());
        }
        if !current_definitions(p) {
            return Err(format!(
                "a profile was measured with other definitions than version {STYLE_VERSION}: recompute it"
            ));
        }
        if p["scope"] != "individual" {
            return Err("only individual profiles are pooled".into());
        }
        if p["catalogue"] != profiles[0]["catalogue"] {
            return Err("the profiles were measured with different catalogues".into());
        }
    }
    let n = profiles.len();
    let mut b = Builder {
        profiles,
        writers: BTreeMap::new(),
        values: BTreeMap::new(),
    };
    let measures = b.measures();
    let letters = b.letters();
    let marks = b.marks();
    let joins = b.joins();
    let mut input = Map::new();
    for key in ["files", "samples", "strokes", "characters"] {
        let total: u64 = profiles
            .iter()
            .filter_map(|p| p["input"][key].as_u64())
            .sum();
        input.insert(key.into(), json!(total));
    }
    let aligned: Vec<&str> = profiles
        .iter()
        .filter_map(|p| p["input"]["alignment"].as_str())
        .collect();
    input.insert(
        "text_aligned".into(),
        json!(profiles.iter().any(|p| p["input"]["text_aligned"] == true)),
    );
    input.insert(
        "alignment".into(),
        json!(["forced", "truth-spans"]
            .into_iter()
            .find(|a| aligned.contains(a))
            .unwrap_or("none")),
    );
    for key in [
        "languages",
        "scripts",
        "roles",
        "excluded",
        "input_methods",
        "devices",
        "rulings",
        "notice_versions",
    ] {
        let mut m = Map::new();
        for p in profiles {
            add_counts(&mut m, &p["input"][key]);
        }
        input.insert(key.into(), Value::Object(m));
    }
    let pressure = ["variable", "constant"]
        .into_iter()
        .find(|c| {
            profiles
                .iter()
                .any(|p| p["input"]["channels"]["pressure"] == *c)
        })
        .unwrap_or("absent");
    input.insert(
        "channels".into(),
        json!({
            "time": profiles.iter().any(|p| p["input"]["channels"]["time"] == true),
            "pressure": pressure,
            "tilt": profiles.iter().any(|p| p["input"]["channels"]["tilt"] == true),
        }),
    );
    input.insert("length_units".into(), json!(["x_height"]));
    let mut profile = json!({
        "format": "inkcommons-style-profile",
        "version": 1,
        "catalogue": profiles[0]["catalogue"],
        "created": created,
        "tool": {
            "name": "inkinbox-population",
            "version": env!("CARGO_PKG_VERSION"),
            "parameters": {
                "method": "pooled", "min_writers": MIN_WRITERS as u64, "bootstrap": BOOTSTRAP as u64,
                "seed": SEED, "modes": MODES as u64, "style_definitions": STYLE_VERSION,
            },
        },
        "scope": "population",
        "population": { "writers": n, "method": "pooled" },
        "input": input,
        "frame": profiles[0]["frame"],
        "measures": measures,
        "letters": letters,
        "marks": marks,
        "joins": joins,
        "privacy": { "classification": "aggregate", "publishable": n >= MIN_WRITERS },
    });
    for g in GROUPS {
        profile[g] = b.group(g);
    }
    Ok(Pooled {
        profile,
        writers: b.writers,
        values: b.values,
    })
}

/// One writer against the set, for every continuous summary of the
/// population: the writer's mean, its z-score against the between-writer
/// distribution and its percentile among the set's writers (half of the ties
/// counted below). The writer may or may not be in the set.
pub fn compare(pooled: &Pooled, writer: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    for (path, means) in &pooled.values {
        let own = get_path(writer, path);
        let Some(value) = is_ok(own).then(|| num(&own["within"]["mean"])).flatten() else {
            continue;
        };
        let between = &get_path(&pooled.profile, path)["between"];
        let (Some(m), Some(s)) = (num(&between["mean"]), num(&between["sd"])) else {
            continue;
        };
        let below = means.iter().filter(|x| **x < value).count() as f64;
        let ties = means.iter().filter(|x| **x == value).count() as f64;
        let z = (s > 0.0).then(|| round4((value - m) / s));
        out.insert(
            path.clone(),
            json!({
                "value": value, "z": z,
                "percentile": round4(100.0 * (below + 0.5 * ties) / means.len() as f64),
            }),
        );
    }
    out
}

/// Keep only the status of an element that is not `ok`, recursively.
fn strip(v: &mut Value) {
    const KEEP: [&str; 10] = [
        "n", "n_of", "status", "reason", "fallback", "level", "kind", "unit", "coverage", "class",
    ];
    let Some(obj) = v.as_object_mut() else { return };
    if obj.get("status").is_some_and(|s| s != "ok") {
        obj.retain(|k, _| KEEP.contains(&k.as_str()));
        obj.entry("reason").or_insert(json!("too_few_writers"));
        return;
    }
    for (_, child) in obj.iter_mut() {
        if let Some(a) = child.as_array_mut() {
            a.iter_mut().for_each(strip);
        } else {
            strip(child);
        }
    }
}

/// The population as a file for the maintainer to download: only from
/// [MIN_WRITERS] writers, with every element measured by fewer writers
/// reduced to its status.
pub fn export(pooled: &Pooled) -> Result<Value, String> {
    let n = pooled.profile["population"]["writers"]
        .as_u64()
        .unwrap_or(0) as usize;
    if n < MIN_WRITERS {
        return Err(format!(
            "a population is exported only from {MIN_WRITERS} writers (this set has {n})"
        ));
    }
    let mut out = pooled.profile.clone();
    for section in ["measures", "letters", "marks", "joins"]
        .into_iter()
        .chain(GROUPS)
    {
        if let Some(obj) = out[section].as_object_mut() {
            obj.values_mut().for_each(strip);
        }
    }
    Ok(out)
}
