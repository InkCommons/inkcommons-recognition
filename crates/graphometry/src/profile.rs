// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Build an `inkcommons-style-profile` v1 object (ADR 0043, section 3) from
//! the samples of one writer.
//!
//! Pure computation: no file system, no network. The caller asserts that all
//! samples come from one writer, chooses which samples may be used (training
//! only, ADR 0043 section 6) and handles the result as personal data.
//!
//! The output holds no ink, no per-sample value, no text and no identifier.
//! Elements with too few observations carry only their status and fallback.
use crate::style::{measure_line, AlignedLine, LineStyle, STYLE_VERSION};
use inkcommons_recognizer::Ink;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// Catalogue version written in every profile.
pub const CATALOGUE: &str = "inkcommons-graphometry-measures/1";
/// Quantiles are written only from this many observations (ADR 0043, 3.13).
pub const MIN_N_QUANTILES: usize = 20;
/// A summary below this count is `low_n`.
pub const MIN_N_SUMMARY: usize = 5;
/// Shape modes need this many instances.
pub const MIN_N_MODES: usize = 10;

const BODY: &str = "acemnorsuvwxz";
const ASCENDERS: &str = "bdfhklt";
const DESCENDERS: &str = "gjpqy";
const ROUNDS: &str = "acdgoq";

/// Role of a sample. Only training samples may feed a profile used for
/// generation; unrouted samples are allowed for inspection only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Training,
    Unrouted,
}

/// Counted metadata of one sample. Never a name, path, date or text.
#[derive(Clone, Debug, Default)]
pub struct SampleMeta {
    pub language: Option<String>,
    pub script: Option<String>,
    pub input_method: Option<String>,
    pub device: Option<String>,
    pub ruling: Option<String>,
    pub notice: Option<String>,
}

/// One sample: its ink, and when known its text with a character index per point.
pub struct Sample<'a> {
    pub ink: &'a Ink,
    pub text: Option<&'a str>,
    pub letters: Option<&'a [Vec<u32>]>,
    pub role: Role,
    pub meta: SampleMeta,
}

/// Parameters written into `tool.parameters`.
#[derive(Clone, Debug)]
pub struct Options {
    pub points: usize,
    pub modes: usize,
    pub min_n_shape: usize,
    pub bootstrap: usize,
    pub seed: u64,
    /// Month of creation, `YYYY-MM`.
    pub created: String,
    pub commit: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            points: 32,
            modes: 4,
            min_n_shape: 5,
            bootstrap: 200,
            seed: 1,
            created: "1970-01".into(),
            commit: None,
        }
    }
}

/// Input files and exclusions, counted by the caller.
#[derive(Clone, Debug, Default)]
pub struct InputCounts {
    pub files: usize,
    /// Samples left out, by reason (`dev`, `test`, `eval`, `unrouted`, `restricted`, `unreadable`).
    pub excluded: BTreeMap<String, usize>,
    /// Character indices come from a forced text-to-ink alignment rather
    /// than from truth spans (synthetic ink, annotated captures).
    pub forced_alignment: bool,
}

type P = (f64, f64);

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn round4(x: f64) -> f64 {
    (x * 1e4).round() / 1e4
}

fn quantile(sorted: &[f64], q: f64) -> f64 {
    let pos = q * (sorted.len() - 1) as f64;
    let (lo, hi) = (pos.floor() as usize, pos.ceil() as usize);
    sorted[lo] + (sorted[hi] - sorted[lo]) * (pos - lo as f64)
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

fn unavailable(reason: &str, n_of: &str) -> Value {
    json!({ "n": 0, "n_of": n_of, "status": "unavailable", "reason": reason })
}

/// A continuous or count summary with a bootstrap interval of the mean.
fn summary(
    values: &[f64],
    kind: &str,
    unit: &str,
    n_of: &str,
    rng: &mut Rng,
    boot: usize,
) -> Value {
    let mut v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return unavailable("too_few", n_of);
    }
    v.sort_by(f64::total_cmp);
    let mut within = json!({ "mean": round4(mean(&v)), "sd": round4(sd(&v)) });
    if v.len() >= MIN_N_QUANTILES {
        for (k, q) in [
            ("q05", 0.05),
            ("q25", 0.25),
            ("median", 0.5),
            ("q75", 0.75),
            ("q95", 0.95),
        ] {
            within[k] = json!(round4(quantile(&v, q)));
        }
    }
    let mut out = json!({
        "kind": kind, "unit": unit, "n": v.len(), "n_of": n_of,
        "status": if v.len() >= MIN_N_SUMMARY { "ok" } else { "low_n" },
        "within": within,
    });
    if v.len() < MIN_N_SUMMARY {
        out["reason"] = json!("too_few");
    } else if boot > 0 {
        let mut means: Vec<f64> = (0..boot)
            .map(|_| (0..v.len()).map(|_| v[rng.below(v.len())]).sum::<f64>() / v.len() as f64)
            .collect();
        means.sort_by(f64::total_cmp);
        out["estimate"] = json!({
            "mean_ci95": [round4(quantile(&means, 0.025)), round4(quantile(&means, 0.975))],
            "method": "bootstrap over samples"
        });
    }
    out
}

fn categorical(counts: &BTreeMap<String, usize>, n_of: &str) -> Value {
    let n: usize = counts.values().sum();
    if n == 0 {
        return unavailable("too_few", n_of);
    }
    let frequencies: Map<String, Value> = counts
        .iter()
        .map(|(k, c)| (k.clone(), json!(round4(*c as f64 / n as f64))))
        .collect();
    let mut out = json!({
        "kind": "categorical", "unit": "1", "n": n, "n_of": n_of,
        "status": if n >= MIN_N_SUMMARY { "ok" } else { "low_n" },
        "within": { "frequencies": frequencies },
    });
    if n < MIN_N_SUMMARY {
        out["reason"] = json!("too_few");
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn measure(
    level: &str,
    kind: &str,
    unit: &str,
    n_of: &str,
    values: &[f64],
    coverage: f64,
    rng: &mut Rng,
    boot: usize,
) -> Value {
    let mut out = summary(values, kind, unit, n_of, rng, boot);
    out["level"] = json!(level);
    out["kind"] = json!(kind);
    out["unit"] = json!(unit);
    out["coverage"] = json!(round4(coverage.clamp(0.0, 1.0)));
    out
}

fn measure_unavailable(level: &str, kind: &str, unit: &str, n_of: &str, reason: &str) -> Value {
    json!({ "level": level, "kind": kind, "unit": unit, "n": 0, "n_of": n_of,
            "status": "unavailable", "reason": reason, "coverage": 0.0 })
}

/// Resample a polyline to `k` points equally spaced along its arc length.
pub fn resample(path: &[P], k: usize) -> Vec<P> {
    if path.is_empty() {
        return Vec::new();
    }
    let mut arc = vec![0.0];
    for w in path.windows(2) {
        let d = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
        arc.push(arc.last().unwrap() + d);
    }
    let total = *arc.last().unwrap();
    (0..k)
        .map(|i| {
            let s = if k > 1 {
                total * i as f64 / (k - 1) as f64
            } else {
                0.0
            };
            let j = arc
                .partition_point(|&a| a < s)
                .clamp(1, path.len().max(2) - 1)
                .min(path.len() - 1);
            if path.len() == 1 || arc[j] <= arc[j - 1] {
                return path[j.min(path.len() - 1)];
            }
            let f = ((s - arc[j - 1]) / (arc[j] - arc[j - 1])).clamp(0.0, 1.0);
            (
                path[j - 1].0 + f * (path[j].0 - path[j - 1].0),
                path[j - 1].1 + f * (path[j].1 - path[j - 1].1),
            )
        })
        .collect()
}

/// Vertical turn of a path at a point: a top, a bottom, or neither.
#[derive(Clone, Copy, PartialEq)]
enum Turn {
    Top,
    Bottom,
    None,
}

/// Smallest prominence of a landmark, in x-heights.
const LANDMARK_PROMINENCE: f64 = 0.1;

/// The tops and bottoms of a path (local extrema of y, plateaus included),
/// ends excluded, that stand at least [`LANDMARK_PROMINENCE`] above (below)
/// the path on both sides before it climbs higher (sinks lower) or ends. A
/// wobble of the barycentre is not a landmark: taking each instance's
/// extreme point there would deepen the wobble at each iteration.
fn turns(path: &[P]) -> Vec<Turn> {
    let ys: Vec<f64> = path.iter().map(|p| p.1).collect();
    // How far the path drops from `j` on one side before it passes y[j],
    // with `sign` 1 for a top and -1 for a bottom.
    let drop = |j: usize, side: &mut dyn Iterator<Item = usize>, sign: f64| -> f64 {
        let mut deepest: f64 = 0.0;
        for i in side {
            let d = sign * (ys[j] - ys[i]);
            if d < 0.0 {
                break;
            }
            deepest = deepest.max(d);
        }
        deepest
    };
    (0..path.len())
        .map(|j| {
            if j == 0 || j + 1 == path.len() {
                return Turn::None;
            }
            let (a, y, b) = (ys[j - 1], ys[j], ys[j + 1]);
            let (turn, sign) = if y >= a && y >= b && (y > a || y > b) {
                (Turn::Top, 1.0)
            } else if y <= a && y <= b && (y < a || y < b) {
                (Turn::Bottom, -1.0)
            } else {
                return Turn::None;
            };
            let left = drop(j, &mut (0..j).rev(), sign);
            let right = drop(j, &mut (j + 1..path.len()), sign);
            if left.min(right) >= LANDMARK_PROMINENCE {
                turn
            } else {
                Turn::None
            }
        })
        .collect()
}

/// Barycentre points on each side of a landmark where its instance's
/// extreme point is looked for.
const LANDMARK_REACH: usize = 1;

/// Iterations of DTW barycentre averaging.
const DBA_ITERATIONS: usize = 8;

/// Squared distance of two points.
fn d2(a: P, b: P) -> f64 {
    (a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)
}

/// DTW warping path of `a` onto `b` (pairs of indices), and its cost.
fn dtw_path(a: &[P], b: &[P]) -> (Vec<(usize, usize)>, f64) {
    let (n, m) = (a.len(), b.len());
    let mut cost = vec![f64::INFINITY; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    cost[0] = 0.0;
    for i in 1..=n {
        for j in 1..=m {
            let best = cost[at(i - 1, j - 1)]
                .min(cost[at(i - 1, j)])
                .min(cost[at(i, j - 1)]);
            cost[at(i, j)] = best + d2(a[i - 1], b[j - 1]).sqrt();
        }
    }
    let (mut i, mut j) = (n, m);
    let mut path = vec![(n - 1, m - 1)];
    while i > 1 || j > 1 {
        let moves = [
            (i.wrapping_sub(1), j.wrapping_sub(1)),
            (i.wrapping_sub(1), j),
            (i, j.wrapping_sub(1)),
        ];
        let (ni, nj) = moves
            .into_iter()
            .filter(|&(x, y)| x >= 1 && y >= 1 && x <= n && y <= m)
            .min_by(|&(x1, y1), &(x2, y2)| cost[at(x1, y1)].total_cmp(&cost[at(x2, y2)]))
            .unwrap();
        i = ni;
        j = nj;
        path.push((i - 1, j - 1));
    }
    path.reverse();
    (path, cost[at(n, m)])
}

/// Each instance re-expressed on the points of the DTW barycentre of all
/// (DBA, Petitjean et al. 2011): point `j` of a warped instance is the mean
/// of its points matched to point `j` of the barycentre, except at the
/// barycentre's tops and bottoms (landmarks), where it is the highest or the
/// lowest of them: a mean would flatten every cusp (the top of an i, the foot
/// of a stem) a little more at each iteration. The barycentre starts
/// from the medoid. All instances have the same number of points.
fn warp_to_barycentre(instances: &[Vec<P>], iterations: usize) -> Vec<Vec<P>> {
    let n = instances.len();
    if n < 2 || instances[0].len() < 2 {
        return instances.to_vec();
    }
    let k = instances[0].len();
    let medoid = (0..n)
        .min_by(|&a, &b| {
            let total = |x: usize| -> f64 {
                (0..n)
                    .map(|y| dtw_path(&instances[x], &instances[y]).1)
                    .sum()
            };
            total(a).total_cmp(&total(b))
        })
        .unwrap();
    let mut centre = instances[medoid].clone();
    let warp = |centre: &[P]| -> Vec<Vec<P>> {
        let turn = turns(centre);
        instances
            .iter()
            .map(|inst| {
                let (path, _) = dtw_path(inst, centre);
                let mut matched: Vec<Vec<P>> = vec![Vec::new(); k];
                for (i, j) in path {
                    matched[j].push(inst[i]);
                }
                matched
                    .iter()
                    .enumerate()
                    .map(|(j, m)| {
                        // A landmark takes its instance's extreme point
                        // matched to it or to a neighbouring point.
                        let near = || {
                            matched
                                [j.saturating_sub(LANDMARK_REACH)..(j + LANDMARK_REACH + 1).min(k)]
                                .iter()
                                .flatten()
                        };
                        match turn[j] {
                            Turn::Top => *near().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap(),
                            Turn::Bottom => *near().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap(),
                            Turn::None => {
                                let (x, y) =
                                    m.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
                                (x / m.len() as f64, y / m.len() as f64)
                            }
                        }
                    })
                    .collect()
            })
            .collect()
    };
    for _ in 0..iterations {
        let warped = warp(&centre);
        let next: Vec<P> = (0..k)
            .map(|j| {
                let (x, y) = warped
                    .iter()
                    .fold((0.0, 0.0), |a, w| (a.0 + w[j].0, a.1 + w[j].1));
                (x / n as f64, y / n as f64)
            })
            .collect();
        let moved = centre
            .iter()
            .zip(&next)
            .map(|(a, b)| d2(*a, *b))
            .sum::<f64>();
        centre = next;
        if moved < 1e-12 {
            break;
        }
    }
    warp(&centre)
}

/// Point distribution model of instances (polylines), on `k` points each.
fn shape(instances: &[Vec<P>], opts: &Options) -> Value {
    let n = instances.len();
    if n < opts.min_n_shape {
        return json!({ "n": n, "n_of": "instances", "status": if n == 0 { "unavailable" } else { "low_n" }, "reason": "too_few" });
    }
    let k = opts.points;
    let dim = 2 * k;
    // Instances warped onto their DTW barycentre: arches, cusps and turns that
    // fall at slightly different arc lengths line up instead of averaging out.
    let resampled: Vec<Vec<P>> = instances.iter().map(|i| resample(i, k)).collect();
    let warped = warp_to_barycentre(&resampled, DBA_ITERATIONS);
    let flat: Vec<Vec<f64>> = warped
        .iter()
        .map(|s| s.iter().flat_map(|p| [p.0, p.1]).collect())
        .collect();
    let mu: Vec<f64> = (0..dim)
        .map(|d| flat.iter().map(|v| v[d]).sum::<f64>() / n as f64)
        .collect();
    let centred: Vec<Vec<f64>> = flat
        .iter()
        .map(|v| v.iter().zip(&mu).map(|(a, b)| a - b).collect())
        .collect();
    let total_var: f64 = centred
        .iter()
        .map(|v| v.iter().map(|x| x * x).sum::<f64>())
        .sum::<f64>()
        / (n - 1).max(1) as f64;
    let mut modes = Vec::new();
    let mut explained = 0.0;
    if n >= MIN_N_MODES {
        // Power iteration with deflation on the covariance, without forming it.
        let mut basis: Vec<Vec<f64>> = Vec::new();
        for m in 0..opts.modes.min(n - 1) {
            let mut v: Vec<f64> = (0..dim)
                .map(|d| ((d * 7 + m * 13) % 11) as f64 - 5.0)
                .collect();
            let mut lambda = 0.0;
            for _ in 0..200 {
                for b in &basis {
                    let dot: f64 = v.iter().zip(b).map(|(a, c)| a * c).sum();
                    v.iter_mut().zip(b).for_each(|(a, c)| *a -= dot * c);
                }
                let mut w = vec![0.0; dim];
                for c in &centred {
                    let dot: f64 = c.iter().zip(&v).map(|(a, b)| a * b).sum();
                    w.iter_mut().zip(c).for_each(|(a, b)| *a += dot * b);
                }
                let norm = w.iter().map(|x| x * x).sum::<f64>().sqrt();
                if norm < 1e-15 {
                    break;
                }
                lambda = norm / (n - 1) as f64;
                v = w.into_iter().map(|x| x / norm).collect();
            }
            if lambda <= 1e-12 {
                break;
            }
            explained += lambda;
            modes.push(json!({
                "variance": round4(lambda),
                "vector": v.chunks(2).map(|c| json!([round4(c[0]), round4(c[1])])).collect::<Vec<_>>(),
            }));
            basis.push(v);
        }
    }
    let residual = ((total_var - explained).max(0.0) / dim as f64).sqrt();
    let mut out = json!({
        "n": n, "n_of": "instances", "status": "ok", "points": k, "parameterisation": "arc_length",
        "mean": mu.chunks(2).map(|c| json!([round4(c[0]), round4(c[1])])).collect::<Vec<_>>(),
        "residual_sd": round4(residual),
    });
    if !modes.is_empty() {
        out["modes"] = json!(modes);
    }
    out
}

/// One aligned sample in the profile frame: x-heights, baseline at y = 0,
/// y up, de-slanted. Points keep their stroke, time, pressure and character.
struct Framed {
    strokes: Vec<Vec<FPoint>>,
    chars: Vec<char>,
    style: LineStyle,
}

#[derive(Clone, Copy)]
struct FPoint {
    p: P,
    t: Option<f64>,
    c: usize,
}

fn frame(sample: &Sample<'_>) -> Option<Framed> {
    let (text, letters) = (sample.text?, sample.letters?);
    let style = measure_line(&AlignedLine {
        ink: sample.ink,
        letters,
        text,
    })
    .ok()?;
    let xh = style.x_height?;
    let shear = style.slant.unwrap_or(0.0);
    let angle = style.baseline_angle.unwrap_or(0.0).to_radians();
    let (sin, cos) = angle.sin_cos();
    let chars: Vec<char> = text.chars().collect();
    let mut strokes: Vec<Vec<FPoint>> = sample
        .ink
        .strokes
        .iter()
        .zip(letters)
        .map(|(s, l)| {
            s.points
                .iter()
                .zip(l)
                .map(|(q, &c)| {
                    let (x, y) = (f64::from(q.x), f64::from(q.y));
                    let (x, y) = (x * cos + y * sin, -x * sin + y * cos);
                    FPoint {
                        p: ((x + shear * y) / xh, -y / xh),
                        t: q.t.map(f64::from),
                        c: c as usize,
                    }
                })
                .collect()
        })
        .collect();
    // Baseline: median bottom of body letters.
    let mut bottoms: Vec<f64> = (0..chars.len())
        .filter(|&i| BODY.contains(chars[i]))
        .filter_map(|i| {
            strokes
                .iter()
                .flatten()
                .filter(|p| p.c == i)
                .map(|p| p.p.1)
                .reduce(f64::min)
        })
        .collect();
    if bottoms.is_empty() {
        return None;
    }
    bottoms.sort_by(f64::total_cmp);
    let base = bottoms[bottoms.len() / 2];
    strokes.iter_mut().flatten().for_each(|p| p.p.1 -= base);
    Some(Framed {
        strokes,
        chars,
        style,
    })
}

/// Letters whose exit joins the next letter from the top of the body.
const HIGH_EXITS: &str = "bovwô";

/// Highest valley taken as a join point, in x-heights above the baseline.
const VALLEY_HEIGHT: f64 = 0.45;

/// Lowest valley taken as a join point: the bottom of a descender is not a
/// join, whatever its distance to the aligned boundary.
const VALLEY_DEPTH: f64 = -0.3;

/// Move each letter boundary inside a stroke to the join, as the engine
/// draws it: a little up the exit, [EXIT_RISE] above the join valley.
///
/// Alignment boundaries can fall anywhere along the connecting stroke, up to
/// about half a letter away. The middle of each aligned run (halfway along
/// its arc length) still lies inside the right letter, so the valley is
/// searched between the middles of the two runs: the local minimum near the
/// baseline that is closest to the aligned boundary. Every letter then has
/// its entry and exit of the same extent in every context, so shapes average
/// and cluster by form instead of by neighbour, whatever the alignment noise.
/// A boundary already within [KEEP_NEAR] of the join stays as aligned. After
/// a high exit ([HIGH_EXITS]), or with no valley between the middles, the
/// boundary also stays as aligned.
fn trim_at_valleys(strokes: &mut [Vec<FPoint>], chars: &[char]) {
    for s in strokes.iter_mut() {
        if s.len() < 3 {
            continue;
        }
        let mut arc = vec![0.0];
        for w in s.windows(2) {
            arc.push(arc.last().unwrap() + (w[1].p.0 - w[0].p.0).hypot(w[1].p.1 - w[0].p.1));
        }
        // Runs of one character: [start, end) in point indices.
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for k in 0..s.len() {
            if k == 0 || s[k].c != s[k - 1].c {
                runs.push((k, k + 1));
            } else {
                runs.last_mut().unwrap().1 = k + 1;
            }
        }
        let centre = |r: (usize, usize)| (arc[r.0] + arc[r.1 - 1]) / 2.0;
        let mut cuts = Vec::new();
        for w in runs.windows(2) {
            let (left, right) = (w[0], w[1]);
            let k = right.0;
            // After a high exit the join leaves from the top: the only valley
            // nearby is the next letter's own first stroke.
            let high = chars
                .get(s[k - 1].c)
                .is_some_and(|c| HIGH_EXITS.contains(c.to_lowercase().next().unwrap_or(*c)));
            if high {
                continue;
            }
            let (lo, hi) = (centre(left), centre(right));
            let valley = (left.0.max(1)..right.1.min(s.len() - 1))
                .filter(|&j| arc[j] > lo && arc[j] < hi)
                .filter(|&j| {
                    let y = s[j].p.1;
                    (VALLEY_DEPTH..=VALLEY_HEIGHT).contains(&y)
                        && y <= s[j - 1].p.1
                        && y <= s[j + 1].p.1
                })
                .min_by(|&a, &b| (arc[a] - arc[k]).abs().total_cmp(&(arc[b] - arc[k]).abs()));
            cuts.push((k, valley, s[k - 1].c, s[k].c));
        }
        for (k, valley, before, after) in cuts {
            let Some(v) = valley else { continue };
            // The engine's own convention: a letter ends a little up its exit,
            // where the join to the next letter starts.
            let v = (v..s.len())
                .find(|&j| s[j].p.1 >= s[v].p.1 + EXIT_RISE)
                .unwrap_or(v);
            // A boundary already at the join is kept as aligned.
            if (arc[v] - arc[k]).abs() <= KEEP_NEAR {
                continue;
            }
            if v < k {
                (v..k).for_each(|j| s[j].c = after);
            } else {
                (k..v).for_each(|j| s[j].c = before);
            }
        }
    }
}

/// Body letters whose top is the x-height (as in the line measures).
const X_HEIGHT_LETTERS: &str = "acemnouvwx";

/// Scale a sample so that its body letters, once cut at their joins, reach
/// one x-height.
///
/// The line measures take the x-height from the raw alignment, where a body
/// letter can hold part of a neighbour's stem or loop: the x-height comes out
/// too large and every letter of the sample too small. The median top of the
/// cut body letters is the x-height the templates are drawn at. Only a
/// correction between 0.7 and 1.3 is applied, from three letters on.
fn level_body(strokes: &mut [Vec<FPoint>], chars: &[char]) {
    let mut tops: Vec<f64> = (0..chars.len())
        .filter(|&i| X_HEIGHT_LETTERS.contains(chars[i]))
        .filter_map(|i| {
            strokes
                .iter()
                .flatten()
                .filter(|p| p.c == i)
                .map(|p| p.p.1)
                .reduce(f64::max)
        })
        .collect();
    if tops.len() < 3 {
        return;
    }
    tops.sort_by(f64::total_cmp);
    let top = tops[tops.len() / 2];
    if !(0.7..=1.3).contains(&top) {
        return;
    }
    for p in strokes.iter_mut().flatten() {
        p.p = (p.p.0 / top, p.p.1 / top);
    }
}

/// Letters whose stem rises above [ASCENDER_LEVEL] (t is left out: a short
/// t is a common form).
const STEM_UP: &str = "bdhkl";
/// Letters whose stem or loop falls below [DESCENDER_LEVEL] (f is left out:
/// many writers do not loop it).
const STEM_DOWN: &str = "gjpqy";
/// Height above which a point belongs to an ascender, in x-heights.
const ASCENDER_LEVEL: f64 = 1.4;
/// Depth below which a point belongs to a descender, in x-heights.
const DESCENDER_LEVEL: f64 = -0.5;

/// Whether the points of letter `c` reach its ascender or descender, when
/// it has one.
fn has_excursion(c: char, ys: impl Iterator<Item = f64>) -> bool {
    let c = c.to_lowercase().next().unwrap_or(c);
    let (up, down) = (STEM_UP.contains(c), STEM_DOWN.contains(c));
    if !up && !down {
        return true;
    }
    let (lo, hi) = ys.fold((f64::INFINITY, f64::NEG_INFINITY), |a, y| {
        (a.0.min(y), a.1.max(y))
    });
    (!up || hi > ASCENDER_LEVEL) && (!down || lo < DESCENDER_LEVEL)
}

/// Give back to an ascender or descender letter the stem or loop that the
/// alignment put on a neighbour.
///
/// The alignment can cut a d after its bowl, so that its stem goes to the
/// next letter, or give the stem of an l to the letter before. A letter of
/// [STEM_UP] (or [STEM_DOWN]) with no point beyond the level takes the
/// excursion of the run that follows it in the same stroke, up to the next
/// join (the first valley after it for a stem, the rise back to the baseline
/// for a loop), or else the excursion that ends the run before it, from the
/// previous join. A neighbour of the same kind keeps its own. A whole stroke
/// beyond the level put on a neighbour of another kind is given back too.
fn own_excursions(strokes: &mut [Vec<FPoint>], chars: &[char]) {
    let kind = |i: usize| -> Option<bool> {
        let c = chars.get(i)?.to_lowercase().next()?;
        if STEM_UP.contains(c) {
            Some(true)
        } else if STEM_DOWN.contains(c) {
            Some(false)
        } else {
            None
        }
    };
    let beyond = |up: bool, y: f64| {
        if up {
            y > ASCENDER_LEVEL
        } else {
            y < DESCENDER_LEVEL
        }
    };
    for letter in 0..chars.len() {
        let Some(up) = kind(letter) else { continue };
        let reaches = |strokes: &[Vec<FPoint>]| {
            strokes
                .iter()
                .flatten()
                .any(|p| p.c == letter && beyond(up, p.p.1))
        };
        if !strokes.iter().flatten().any(|p| p.c == letter) || reaches(strokes) {
            continue;
        }
        let other = |c: usize| c != letter && kind(c) != Some(up);
        let valley = |s: &[FPoint], j: usize| {
            j > 0
                && j + 1 < s.len()
                && (VALLEY_DEPTH..=VALLEY_HEIGHT).contains(&s[j].p.1)
                && s[j].p.1 <= s[j - 1].p.1
                && s[j].p.1 <= s[j + 1].p.1
        };
        // A join point: a little up the exit from a valley.
        let rise_from = |s: &[FPoint], v: usize| {
            (v..s.len())
                .find(|&j| s[j].p.1 >= s[v].p.1 + EXIT_RISE)
                .unwrap_or(v)
        };
        'strokes: for s in strokes.iter_mut() {
            let n = s.len();
            for k in 1..n {
                // The run after the letter: its first excursion, up to the next join.
                if s[k - 1].c == letter && other(s[k].c) {
                    let next = s[k].c;
                    let end = (k..n).find(|&j| s[j].c != next).unwrap_or(n);
                    let Some(e0) = (k..end).find(|&j| beyond(up, s[j].p.1)) else {
                        continue;
                    };
                    let e1 = (e0..end).find(|&j| !beyond(up, s[j].p.1)).unwrap_or(end);
                    let cut = if up {
                        (e1..end).find(|&j| valley(s, j)).map(|v| rise_from(s, v))
                    } else {
                        (e1..end).find(|&j| s[j].p.1 >= EXIT_RISE)
                    };
                    if let Some(cut) = cut {
                        (k..cut).for_each(|j| s[j].c = letter);
                        break 'strokes;
                    }
                }
                // The run before the letter: its last excursion, from the previous join.
                if s[k].c == letter && other(s[k - 1].c) {
                    let prev = s[k - 1].c;
                    let start = (0..k).rev().find(|&j| s[j].c != prev).map_or(0, |j| j + 1);
                    let Some(e1) = (start..k).rev().find(|&j| beyond(up, s[j].p.1)) else {
                        continue;
                    };
                    let e0 = (start..=e1)
                        .rev()
                        .find(|&j| !beyond(up, s[j].p.1))
                        .unwrap_or(start);
                    if let Some(v) = (start..=e0).rev().find(|&j| valley(s, j)) {
                        let cut = rise_from(s, v).min(e0);
                        (cut..k).for_each(|j| s[j].c = letter);
                        break 'strokes;
                    }
                }
            }
        }
        if reaches(strokes) {
            continue;
        }
        // A whole stroke beyond the level on the letter just before or after.
        if let Some(s) = strokes.iter_mut().find(|s| {
            let c = s.first().map_or(usize::MAX, |p| p.c);
            (c + 1 == letter || c == letter + 1)
                && other(c)
                && s.iter().all(|p| p.c == c)
                && s.iter().any(|p| beyond(up, p.p.1))
        }) {
            s.iter_mut().for_each(|p| p.c = letter);
        }
    }
}

/// Rise above the join valley where one letter ends and the next begins, in
/// x-heights (where the engine starts its joins).
const EXIT_RISE: f64 = 0.1;

/// An aligned boundary this close to the join point, in x-heights of arc
/// length, is left where it is.
const KEEP_NEAR: f64 = 0.25;

/// The runs of one character, in writing order.
fn runs(f: &Framed, c: usize) -> Vec<Vec<FPoint>> {
    let mut out = Vec::new();
    for s in &f.strokes {
        let mut current: Vec<FPoint> = Vec::new();
        for p in s {
            if p.c == c {
                current.push(*p);
            } else if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
        }
        if !current.is_empty() {
            out.push(current);
        }
    }
    out
}

/// Letter class of a character, as in the profile's class-level joins.
pub fn class_of(c: char) -> &'static str {
    let base = c.to_lowercase().next().unwrap_or(c);
    if c.is_uppercase() {
        "capital"
    } else if c.is_ascii_digit() {
        "digit"
    } else if ROUNDS.contains(base) {
        "round"
    } else if ASCENDERS.contains(base) {
        "ascender"
    } else if DESCENDERS.contains(base) {
        "descender"
    } else if c.is_alphabetic() {
        "body"
    } else {
        "other"
    }
}

fn label(c: char) -> String {
    c.to_string()
}

struct Instance {
    strokes: Vec<Vec<P>>,
    height: f64,
    width: f64,
    bottom: f64,
    duration: Option<f64>,
}

/// Split instances with the modal stroke count into one or two allographs
/// by 2-means on the concatenated resampled strokes.
fn allographs(instances: &[Instance], opts: &Options, rng: &mut Rng, boot: usize) -> Value {
    let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
    instances
        .iter()
        .for_each(|i| *counts.entry(i.strokes.len()).or_default() += 1);
    let modal = counts
        .iter()
        .max_by_key(|(k, c)| (**c, usize::MAX - **k))
        .map(|(k, _)| *k)
        .unwrap_or(1);
    let stroke_count = summary(
        &instances
            .iter()
            .map(|i| i.strokes.len() as f64)
            .collect::<Vec<_>>(),
        "count",
        "1",
        "instances",
        rng,
        0,
    );
    let group: Vec<&Instance> = instances
        .iter()
        .filter(|i| i.strokes.len() == modal)
        .collect();
    let vectors: Vec<Vec<f64>> = group
        .iter()
        .map(|i| {
            i.strokes
                .iter()
                .flat_map(|s| resample(s, opts.points))
                .flat_map(|p| [p.0, p.1])
                .collect()
        })
        .collect();
    let dist = |a: &[f64], b: &[f64]| {
        a.iter()
            .zip(b)
            .map(|(x, y)| (x - y).powi(2))
            .sum::<f64>()
            .sqrt()
    };
    let mut assign = vec![0usize; group.len()];
    let mut method = "single";
    if group.len() >= 2 * opts.min_n_shape {
        // Farthest-point initialisation, then Lloyd iterations.
        let first = 0;
        let second = (0..vectors.len())
            .max_by(|&a, &b| {
                dist(&vectors[a], &vectors[first]).total_cmp(&dist(&vectors[b], &vectors[first]))
            })
            .unwrap();
        let mut centres = [vectors[first].clone(), vectors[second].clone()];
        let mut trial = vec![0usize; group.len()];
        for _ in 0..20 {
            for (i, v) in vectors.iter().enumerate() {
                trial[i] = usize::from(dist(v, &centres[1]) < dist(v, &centres[0]));
            }
            for (c, centre) in centres.iter_mut().enumerate() {
                let members: Vec<&Vec<f64>> = vectors
                    .iter()
                    .zip(&trial)
                    .filter(|(_, a)| **a == c)
                    .map(|(v, _)| v)
                    .collect();
                if !members.is_empty() {
                    *centre = (0..centre.len())
                        .map(|d| members.iter().map(|m| m[d]).sum::<f64>() / members.len() as f64)
                        .collect();
                }
            }
        }
        let sizes = [
            trial.iter().filter(|a| **a == 0).count(),
            trial.iter().filter(|a| **a == 1).count(),
        ];
        // Mean silhouette.
        let sil = (0..vectors.len())
            .map(|i| {
                let own: Vec<f64> = (0..vectors.len())
                    .filter(|&j| j != i && trial[j] == trial[i])
                    .map(|j| dist(&vectors[i], &vectors[j]))
                    .collect();
                let other: Vec<f64> = (0..vectors.len())
                    .filter(|&j| trial[j] != trial[i])
                    .map(|j| dist(&vectors[i], &vectors[j]))
                    .collect();
                if own.is_empty() || other.is_empty() {
                    return 0.0;
                }
                let (a, b) = (mean(&own), mean(&other));
                (b - a) / a.max(b).max(1e-12)
            })
            .sum::<f64>()
            / vectors.len() as f64;
        if sizes.iter().all(|&s| s >= opts.min_n_shape) && sil >= 0.25 {
            assign = trial;
            method = "2-means on resampled strokes, silhouette >= 0.25";
        }
    }
    let k = assign.iter().max().map_or(0, |m| m + 1).max(1);
    let mut out = Map::new();
    for c in 0..k {
        let members: Vec<&&Instance> = group
            .iter()
            .zip(&assign)
            .filter(|(_, a)| **a == c)
            .map(|(i, _)| i)
            .collect();
        let n = members.len();
        let strokes: Vec<Value> = (0..modal)
            .map(|s| {
                let inst: Vec<Vec<P>> = members.iter().map(|m| m.strokes[s].clone()).collect();
                let starts: Vec<f64> = members.iter().map(|m| m.strokes[s][0].1).collect();
                json!({ "shape": shape(&inst, opts), "start": summary(&starts, "continuous", "x_height", "instances", rng, 0) })
            })
            .collect();
        let pick = |f: &dyn Fn(&Instance) -> Option<f64>| -> Vec<f64> {
            members.iter().filter_map(|m| f(m)).collect()
        };
        let mut geometry = json!({
            "height": summary(&pick(&|m| Some(m.height)), "continuous", "x_height", "instances", rng, boot),
            "width": summary(&pick(&|m| Some(m.width)), "continuous", "x_height", "instances", rng, boot),
            "baseline_offset": summary(&pick(&|m| Some(m.bottom)), "continuous", "x_height", "instances", rng, 0),
        });
        let durations = pick(&|m| m.duration);
        let mut entry = json!({
            "n": n, "n_of": "instances",
            "status": if n >= opts.min_n_shape { "ok" } else { "low_n" },
            "frequency": round4(n as f64 / instances.len() as f64),
            "assignment": "cluster", "cluster_method": method,
            "stroke_count": stroke_count.clone(),
            "strokes": strokes,
            "geometry": geometry.take(),
        });
        if !durations.is_empty() {
            entry["timing"] =
                json!({ "duration": summary(&durations, "continuous", "ms", "instances", rng, 0) });
        }
        if n < opts.min_n_shape {
            entry["reason"] = json!("too_few");
        }
        out.insert(format!("c{}", c + 1), entry);
    }
    Value::Object(out)
}

fn letters_section(framed: &[Framed], opts: &Options, rng: &mut Rng, boot: usize) -> Value {
    let mut by_char: BTreeMap<char, Vec<Instance>> = BTreeMap::new();
    for f in framed {
        // Letters are cut at their join valleys, not at the raw alignment.
        let mut strokes = f.strokes.clone();
        trim_at_valleys(&mut strokes, &f.chars);
        own_excursions(&mut strokes, &f.chars);
        level_body(&mut strokes, &f.chars);
        let trimmed = Framed {
            strokes,
            chars: f.chars.clone(),
            style: f.style.clone(),
        };
        let f = &trimmed;
        for (i, &c) in f.chars.iter().enumerate() {
            if c.is_whitespace() {
                continue;
            }
            let r = runs(f, i);
            if r.is_empty() {
                continue;
            }
            let all: Vec<P> = r.iter().flatten().map(|p| p.p).collect();
            // An ascender or descender letter that still lacks its stem or
            // loop is a broken alignment: it would pull the mean towards a
            // different letter.
            if !has_excursion(c, all.iter().map(|p| p.1)) {
                continue;
            }
            let (minx, maxx) = all.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| {
                (a.0.min(p.0), a.1.max(p.0))
            });
            let (miny, maxy) = all.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| {
                (a.0.min(p.1), a.1.max(p.1))
            });
            let times: Vec<f64> = r.iter().flatten().filter_map(|p| p.t).collect();
            let duration = (times.len() == all.len() && !times.is_empty()).then(|| {
                times.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
                    - times.iter().cloned().fold(f64::INFINITY, f64::min)
            });
            by_char.entry(c).or_default().push(Instance {
                strokes: r
                    .iter()
                    .map(|s| s.iter().map(|p| (p.p.0 - minx, p.p.1)).collect())
                    .collect(),
                height: maxy - miny,
                width: maxx - minx,
                bottom: miny,
                duration,
            });
        }
    }
    let mut out = Map::new();
    for (c, instances) in by_char {
        let n = instances.len();
        let class = class_of(c);
        let entry = if n < opts.min_n_shape {
            json!({ "n": n, "n_of": "letters", "status": "low_n", "reason": "too_few", "class": class,
                    "fallback": { "from": format!("class:{class}"), "reason": "too_few" } })
        } else {
            json!({ "n": n, "n_of": "letters", "status": "ok", "class": class,
                    "allographs": allographs(&instances, opts, rng, boot) })
        };
        out.insert(label(c), entry);
    }
    Value::Object(out)
}

/// Marks: the dot of i and j and the bar of t, as the shortest run of the letter.
fn marks_section(framed: &[Framed], opts: &Options, rng: &mut Rng) -> Value {
    let mut out = Map::new();
    for (name, letter) in [("i_dot", 'i'), ("j_dot", 'j'), ("t_bar", 't')] {
        let (mut shapes, mut dx, mut dy) = (Vec::new(), Vec::new(), Vec::new());
        let mut timing: BTreeMap<String, usize> = BTreeMap::new();
        for f in framed {
            for (i, &c) in f.chars.iter().enumerate() {
                if c != letter {
                    continue;
                }
                // Stroke indices of this letter's runs, and the shortest run.
                let mut runs_at: Vec<(usize, Vec<P>)> = Vec::new();
                for (si, s) in f.strokes.iter().enumerate() {
                    let pts: Vec<P> = s.iter().filter(|p| p.c == i).map(|p| p.p).collect();
                    if !pts.is_empty() {
                        runs_at.push((si, pts));
                    }
                }
                if runs_at.len() < 2 {
                    continue;
                }
                let length = |v: &Vec<P>| {
                    v.windows(2)
                        .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
                        .sum::<f64>()
                };
                let (mark_at, mark) = runs_at
                    .iter()
                    .min_by(|a, b| length(&a.1).total_cmp(&length(&b.1)))
                    .unwrap()
                    .clone();
                let body: Vec<P> = runs_at
                    .iter()
                    .filter(|r| r.0 != mark_at)
                    .flat_map(|r| r.1.clone())
                    .collect();
                let body_x = body.iter().map(|p| p.0).sum::<f64>() / body.len() as f64;
                let body_top = body.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
                let cx = mark.iter().map(|p| p.0).sum::<f64>() / mark.len() as f64;
                let cy = mark.iter().map(|p| p.1).sum::<f64>() / mark.len() as f64;
                dx.push(cx - body_x);
                dy.push(cy - body_top);
                let origin = mark.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
                shapes.push(mark.iter().map(|p| (p.0 - origin, p.1)).collect::<Vec<_>>());
                // Timing: right after the letter, after the word, or in between.
                let body_last = runs_at
                    .iter()
                    .filter(|r| r.0 != mark_at)
                    .map(|r| r.0)
                    .max()
                    .unwrap_or(0);
                let word_end = (i..f.chars.len())
                    .take_while(|&j| !f.chars[j].is_whitespace())
                    .last()
                    .unwrap_or(i);
                let word_last_stroke = f
                    .strokes
                    .iter()
                    .enumerate()
                    .filter(|(si, s)| *si != mark_at && s.iter().any(|p| p.c == word_end))
                    .map(|(si, _)| si)
                    .max()
                    .unwrap_or(0);
                let kind = if mark_at == body_last + 1
                    && f.strokes[body_last].last().is_some_and(|p| p.c == i)
                {
                    "letter"
                } else if mark_at > word_last_stroke {
                    "word"
                } else {
                    "lift"
                };
                *timing.entry(kind.into()).or_default() += 1;
            }
        }
        let n = shapes.len();
        let entry = if n == 0 {
            json!({ "n": 0, "n_of": "marks", "status": "unavailable", "reason": "too_few" })
        } else {
            json!({
                "n": n, "n_of": "marks", "status": if n >= opts.min_n_shape { "ok" } else { "low_n" },
                "shape": shape(&shapes, opts),
                "position": {
                    "dx": summary(&dx, "continuous", "x_height", "marks", rng, 0),
                    "dy": summary(&dy, "continuous", "x_height", "marks", rng, 0),
                },
                "timing": categorical(&timing, "marks"),
            })
        };
        let mut entry = entry;
        if n > 0 && n < opts.min_n_shape {
            entry["reason"] = json!("too_few");
        }
        out.insert(name.into(), entry);
    }
    Value::Object(out)
}

/// Joins per bigram and per class pair, with fallback from thin bigrams.
fn joins_section(framed: &[Framed], opts: &Options, rng: &mut Rng) -> Value {
    #[derive(Default)]
    struct Acc {
        connect: Vec<f64>,
        exit: Vec<f64>,
        entry: Vec<f64>,
    }
    let mut bigrams: BTreeMap<String, Acc> = BTreeMap::new();
    let mut classes: BTreeMap<String, Acc> = BTreeMap::new();
    for f in framed {
        for i in 0..f.chars.len().saturating_sub(1) {
            let (a, b) = (f.chars[i], f.chars[i + 1]);
            if a.is_whitespace() || b.is_whitespace() || !a.is_alphabetic() || !b.is_alphabetic() {
                continue;
            }
            let connected = f
                .strokes
                .iter()
                .any(|s| s.windows(2).any(|w| w[0].c == i && w[1].c == i + 1));
            let last_a = f
                .strokes
                .iter()
                .flatten()
                .rev()
                .find(|p| p.c == i)
                .map(|p| p.p.1);
            let first_b = f
                .strokes
                .iter()
                .flatten()
                .find(|p| p.c == i + 1)
                .map(|p| p.p.1);
            for (key, map) in [
                (format!("{a}{b}"), &mut bigrams),
                (format!("{}>{}", class_of(a), class_of(b)), &mut classes),
            ] {
                let acc = map.entry(key).or_default();
                acc.connect.push(f64::from(u8::from(connected)));
                if connected {
                    acc.exit.extend(last_a);
                    acc.entry.extend(first_b);
                }
            }
        }
    }
    let mut out = Map::new();
    let mut emit = |key: String, acc: &Acc, fallback: Option<String>, rng: &mut Rng| {
        let n = acc.connect.len();
        let mut v = json!({
            "n": n, "n_of": "boundaries",
            "status": if n >= opts.min_n_shape { "ok" } else { "low_n" },
            "p_connect": summary(&acc.connect, "continuous", "ratio", "boundaries", rng, 0),
            "exit_height": summary(&acc.exit, "continuous", "x_height", "boundaries", rng, 0),
            "entry_height": summary(&acc.entry, "continuous", "x_height", "boundaries", rng, 0),
        });
        if n < opts.min_n_shape {
            v["reason"] = json!("too_few");
            if let Some(from) = fallback {
                v["fallback"] = json!({ "from": from, "reason": "too_few" });
            }
        }
        out.insert(key, v);
    };
    for (key, acc) in &classes {
        emit(key.clone(), acc, None, rng);
    }
    for (key, acc) in &bigrams {
        let mut chars = key.chars();
        let (a, b) = (chars.next().unwrap(), chars.next().unwrap());
        emit(
            key.clone(),
            acc,
            Some(format!("bigram_class:{}>{}", class_of(a), class_of(b))),
            rng,
        );
    }
    Value::Object(out)
}

fn pauses(sample: &Sample<'_>) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    // (all, within word, between words) pen-up times in ms.
    let (mut all, mut within, mut between) = (Vec::new(), Vec::new(), Vec::new());
    let chars: Option<Vec<char>> = sample.text.map(|t| t.chars().collect());
    let word_of = |i: u32| -> Option<usize> {
        let chars = chars.as_ref()?;
        let i = i as usize;
        Some(
            chars[..=i.min(chars.len().saturating_sub(1))]
                .iter()
                .filter(|c| c.is_whitespace())
                .count(),
        )
    };
    for (k, w) in sample.ink.strokes.windows(2).enumerate() {
        let (Some(a), Some(b)) = (
            w[0].points.last().and_then(|p| p.t),
            w[1].points.first().and_then(|p| p.t),
        ) else {
            continue;
        };
        let gap = f64::from(b - a);
        if !gap.is_finite() || gap < 0.0 {
            continue;
        }
        all.push(gap);
        if let Some(l) = sample.letters {
            let (la, lb) = (l[k].last().copied(), l[k + 1].first().copied());
            if let (Some(la), Some(lb)) = (la, lb) {
                if word_of(la) == word_of(lb) {
                    within.push(gap);
                } else {
                    between.push(gap);
                }
            }
        }
    }
    (all, within, between)
}

fn slant_only(ink: &Ink) -> Option<f64> {
    let mut shears = Vec::new();
    for s in &ink.strokes {
        for w in s.points.windows(2) {
            let (dx, dy) = (f64::from(w[1].x - w[0].x), f64::from(w[1].y - w[0].y));
            if dy > 0.0 && dx.abs() < dy {
                shears.push((-dx / dy, dx.hypot(dy)));
            }
        }
    }
    let total: f64 = shears.iter().map(|s| s.1).sum();
    if total <= 0.0 {
        return None;
    }
    shears.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut acc = 0.0;
    shears
        .iter()
        .find(|s| {
            acc += s.1;
            acc >= total / 2.0
        })
        .map(|s| s.0)
}

/// A selector of one line measure over every aligned line.
type Pick<'a> = dyn Fn(&dyn Fn(&LineStyle) -> Option<f64>) -> Vec<f64> + 'a;

/// The `layout` section (ADR 0043, 3.7): word gap, the line-scale shape of
/// the baseline and of the size, from every aligned line, and the page
/// measures from multi-line samples (`unavailable` without any).
fn layout_section(
    pick: &Pick<'_>,
    pages: &[crate::page::PageStyle],
    rng: &mut Rng,
    boot: usize,
) -> Value {
    let lines = |values: Vec<f64>, rng: &mut Rng| {
        summary(&values, "continuous", "x_height", "lines", rng, boot)
    };
    let paged = |values: Vec<f64>, n_of: &str, rng: &mut Rng| {
        if pages.is_empty() {
            unavailable("no_multiline_sample", n_of)
        } else {
            summary(&values, "continuous", "x_height", n_of, rng, boot)
        }
    };
    let all = |f: &dyn Fn(&crate::page::PageStyle) -> &Vec<f64>| -> Vec<f64> {
        pages.iter().flat_map(|p| f(p).iter().copied()).collect()
    };
    let each = |f: &dyn Fn(&crate::page::PageStyle) -> Option<f64>| -> Vec<f64> {
        pages.iter().filter_map(f).collect()
    };
    json!({
        "word_gap": summary(&pick(&|s| s.word_gap), "continuous", "x_height", "samples", rng, boot),
        "line": {
            "spacing": paged(all(&|p| &p.line_spacing), "line_pairs", rng),
            "left_margin": paged(all(&|p| &p.left_margin), "lines", rng),
            "margin_drift": paged(each(&|p| p.margin_drift), "pages", rng),
            "length": paged(all(&|p| &p.line_length), "lines", rng),
            "right_edge": paged(all(&|p| &p.right_edge), "lines", rng),
            "baseline_bow": lines(pick(&|s| s.baseline_bow), rng),
            "word_offset_sd": lines(pick(&|s| s.word_offset_sd), rng),
        },
        "size_drift": {
            "along_line": lines(pick(&|s| s.size_slope), rng),
            "down_page": paged(each(&|p| p.size_drift), "pages", rng),
        },
    })
}

/// Build the profile. `samples` must be one writer's; only training samples
/// make a profile a generator may use.
pub fn build(samples: &[Sample<'_>], counts: &InputCounts, opts: &Options) -> Value {
    let mut rng = Rng(opts.seed);
    let boot = opts.bootstrap;
    let count = |f: &dyn Fn(&SampleMeta) -> Option<String>| -> Value {
        let mut m: BTreeMap<String, usize> = BTreeMap::new();
        samples
            .iter()
            .filter_map(|s| f(&s.meta))
            .for_each(|k| *m.entry(k).or_default() += 1);
        json!(m)
    };
    let points = || {
        samples
            .iter()
            .flat_map(|s| s.ink.strokes.iter().flat_map(|st| st.points.iter()))
    };
    let time = samples.iter().all(|s| {
        s.ink
            .strokes
            .iter()
            .flat_map(|st| &st.points)
            .all(|p| p.t.is_some())
    });
    let pressures: Vec<f32> = points().filter_map(|p| p.pressure).collect();
    let pressure = if pressures.is_empty() {
        "absent"
    } else if pressures.iter().cloned().fold(f32::NEG_INFINITY, f32::max)
        - pressures.iter().cloned().fold(f32::INFINITY, f32::min)
        > 0.01
    {
        "variable"
    } else {
        "constant"
    };
    let aligned = samples
        .iter()
        .filter(|s| s.text.is_some() && s.letters.is_some())
        .count();
    let mut roles = Map::new();
    for (role, name) in [(Role::Training, "training"), (Role::Unrouted, "unrouted")] {
        let n = samples.iter().filter(|s| s.role == role).count();
        if n > 0 {
            roles.insert(name.into(), json!(n));
        }
    }
    // A page (text with newlines, aligned) counts as its lines for every
    // line-level measure, and gives the page measures of `layout`.
    let split: Vec<Vec<crate::page::PageLine>> = samples
        .iter()
        .map(|s| match (s.text, s.letters) {
            (Some(t), Some(l)) if t.contains('\n') => crate::page::split_lines(s.ink, l, t),
            _ => Vec::new(),
        })
        .collect();
    let pages: Vec<crate::page::PageStyle> = split
        .iter()
        .filter(|lines| lines.len() >= 2)
        .filter_map(|lines| crate::page::measure_page(lines).ok())
        .collect();
    let mut line_samples: Vec<Sample> = Vec::new();
    for (s, lines) in samples.iter().zip(&split) {
        if lines.is_empty() {
            line_samples.push(Sample {
                ink: s.ink,
                text: s.text,
                letters: s.letters,
                role: s.role,
                meta: s.meta.clone(),
            });
        }
        for (ink, letters, text) in lines {
            line_samples.push(Sample {
                ink,
                text: Some(text),
                letters: Some(letters),
                role: s.role,
                meta: s.meta.clone(),
            });
        }
    }
    let framed: Vec<Framed> = line_samples.iter().filter_map(frame).collect();
    let styles: Vec<&LineStyle> = framed.iter().map(|f| &f.style).collect();
    let pick = |f: &dyn Fn(&LineStyle) -> Option<f64>| -> Vec<f64> {
        styles.iter().filter_map(|s| f(s)).collect()
    };
    let total = samples.len();
    let no_align = if aligned == 0 {
        Some("no_text_alignment")
    } else {
        None
    };
    let mut measures = Map::new();
    let mut put = |key: &str,
                   level: &str,
                   kind: &str,
                   unit: &str,
                   n_of: &str,
                   values: Vec<f64>,
                   needs: Option<&str>,
                   covered: Option<usize>,
                   rng: &mut Rng| {
        let v = match needs {
            Some(reason) => measure_unavailable(level, kind, unit, n_of, reason),
            None if values.is_empty() => measure_unavailable(level, kind, unit, n_of, "too_few"),
            None => {
                let covered = covered.unwrap_or(values.len());
                let coverage = if total == 0 {
                    0.0
                } else {
                    covered as f64 / total as f64
                };
                measure(level, kind, unit, n_of, &values, coverage, rng, boot)
            }
        };
        measures.insert(key.into(), v);
    };
    let slants: Vec<f64> = if aligned > 0 {
        pick(&|s| s.slant)
    } else {
        samples.iter().filter_map(|s| slant_only(s.ink)).collect()
    };
    put(
        "word.slant",
        "word",
        "continuous",
        "deg",
        "samples",
        slants.iter().map(|s| s.atan().to_degrees()).collect(),
        None,
        None,
        &mut rng,
    );
    put(
        "letter.ascender_ratio",
        "letter",
        "continuous",
        "ratio",
        "samples",
        pick(&|s| s.ascender_ratio),
        no_align,
        None,
        &mut rng,
    );
    put(
        "letter.descender_ratio",
        "letter",
        "continuous",
        "ratio",
        "samples",
        pick(&|s| s.descender_ratio),
        no_align,
        None,
        &mut rng,
    );
    put(
        "letter.height_cv",
        "letter",
        "continuous",
        "1",
        "samples",
        pick(&|s| s.height_cv),
        no_align,
        None,
        &mut rng,
    );
    put(
        "letter.looped_ascenders",
        "letter",
        "continuous",
        "ratio",
        "samples",
        pick(&|s| s.looped_ascenders),
        no_align,
        None,
        &mut rng,
    );
    put(
        "word.letter_width",
        "word",
        "continuous",
        "x_height",
        "samples",
        pick(&|s| s.letter_width),
        no_align,
        None,
        &mut rng,
    );
    put(
        "word.gap",
        "word",
        "continuous",
        "x_height",
        "samples",
        pick(&|s| s.word_gap),
        no_align,
        None,
        &mut rng,
    );
    put(
        "line.baseline_sd",
        "line",
        "continuous",
        "x_height",
        "samples",
        pick(&|s| s.baseline_sd),
        no_align,
        None,
        &mut rng,
    );
    put(
        "line.baseline_angle",
        "line",
        "continuous",
        "deg",
        "samples",
        pick(&|s| s.baseline_angle),
        no_align,
        None,
        &mut rng,
    );
    put(
        "stroke.connection_rate",
        "stroke",
        "continuous",
        "ratio",
        "samples",
        pick(&|s| s.connection_rate),
        no_align,
        None,
        &mut rng,
    );
    put(
        "stroke.lift_before_round",
        "stroke",
        "continuous",
        "ratio",
        "samples",
        pick(&|s| s.lift_before_round),
        no_align,
        None,
        &mut rng,
    );
    put(
        "stroke.strokes_per_word",
        "stroke",
        "count",
        "1",
        "samples",
        pick(&|s| s.strokes_per_word),
        no_align,
        None,
        &mut rng,
    );
    put(
        "stroke.tremor",
        "stroke",
        "continuous",
        "ratio",
        "samples",
        pick(&|s| s.tremor),
        None,
        None,
        &mut rng,
    );
    let no_time = if time { None } else { Some("no_time_channel") };
    put(
        "kinematics.speed",
        "kinematics",
        "continuous",
        "x_height/s",
        "samples",
        pick(&|s| s.speed),
        no_time.or(no_align),
        None,
        &mut rng,
    );
    let mut timed = 0;
    let (mut all, mut within, mut between) = (Vec::new(), Vec::new(), Vec::new());
    for s in samples {
        let (a, w, b) = pauses(s);
        timed += usize::from(!a.is_empty());
        all.extend(a);
        within.extend(w);
        between.extend(b);
    }
    put(
        "kinematics.pause",
        "kinematics",
        "continuous",
        "ms",
        "pauses",
        all,
        no_time,
        Some(timed),
        &mut rng,
    );
    let pressure_level: Vec<f64> = if pressure == "variable" {
        samples
            .iter()
            .flat_map(|s| s.ink.strokes.iter())
            .filter_map(|st| {
                let v: Vec<f64> = st
                    .points
                    .iter()
                    .filter_map(|p| p.pressure.map(f64::from))
                    .filter(|p| *p > 0.0)
                    .collect();
                (!v.is_empty()).then(|| mean(&v))
            })
            .collect()
    } else {
        Vec::new()
    };
    let pressed = samples
        .iter()
        .filter(|s| {
            s.ink
                .strokes
                .iter()
                .flat_map(|st| &st.points)
                .any(|p| p.pressure.is_some())
        })
        .count();
    let no_pressure = match pressure {
        "variable" => None,
        "constant" => Some("constant_channel"),
        _ => Some("no_pressure"),
    };
    put(
        "pressure.level",
        "pressure",
        "continuous",
        "pressure",
        "strokes",
        pressure_level.clone(),
        no_pressure,
        Some(pressed),
        &mut rng,
    );

    let mut profile = json!({
        "format": "inkcommons-style-profile",
        "version": 1,
        "catalogue": CATALOGUE,
        "created": opts.created,
        "tool": {
            "name": "inkcommons-graphometry",
            "version": env!("CARGO_PKG_VERSION"),
            "parameters": {
                "points_per_stroke": opts.points, "modes": opts.modes, "min_n_shape": opts.min_n_shape,
                "bootstrap": opts.bootstrap, "seed": opts.seed, "style_definitions": STYLE_VERSION,
            },
        },
        "scope": "individual",
        "input": {
            "files": counts.files,
            "samples": samples.len(),
            "strokes": samples.iter().map(|s| s.ink.strokes.len()).sum::<usize>(),
            "characters": samples.iter().filter_map(|s| s.text).map(|t| t.chars().filter(|c| !c.is_whitespace()).count()).sum::<usize>(),
            "text_aligned": aligned > 0,
            "alignment": match (aligned > 0, counts.forced_alignment) {
                (false, _) => "none",
                (true, true) => "forced",
                (true, false) => "truth-spans",
            },
            "languages": count(&|m| m.language.clone()),
            "scripts": count(&|m| m.script.clone()),
            "roles": roles,
            "excluded": counts.excluded,
            "channels": { "time": time, "pressure": pressure, "tilt": false },
            "input_methods": count(&|m| m.input_method.clone()),
            "devices": count(&|m| m.device.clone()),
            "rulings": count(&|m| m.ruling.clone()),
            "notice_versions": count(&|m| m.notice.clone()),
            "length_units": ["x_height"],
        },
        "frame": { "length": "x_height", "origin": "letter baseline-left", "y": "up", "deslanted": true },
        "measures": measures,
        "privacy": { "classification": "personal", "publishable": false },
    });
    if let Some(c) = &opts.commit {
        profile["tool"]["commit"] = json!(c);
    }
    if framed.is_empty() {
        for key in ["letters", "marks", "joins"] {
            profile[key] = json!({});
        }
        profile["layout"] = json!({ "word_gap": unavailable("no_text_alignment", "samples") });
    } else {
        profile["letters"] = letters_section(&framed, opts, &mut rng, boot);
        profile["marks"] = marks_section(&framed, opts, &mut rng);
        profile["joins"] = joins_section(&framed, opts, &mut rng);
        profile["layout"] = layout_section(&pick, &pages, &mut rng, boot);
    }
    profile["kinematics"] = if time {
        json!({ "pauses": {
            "within_words": summary(&within, "continuous", "ms", "pauses", &mut rng, 0),
            "between_words": summary(&between, "continuous", "ms", "pauses", &mut rng, 0),
        }})
    } else {
        json!({ "pauses": unavailable("no_time_channel", "pauses") })
    };
    profile["pressure"] = match no_pressure {
        None => {
            json!({ "level": summary(&pressure_level, "continuous", "pressure", "strokes", &mut rng, 0) })
        }
        Some(reason) => json!({ "level": unavailable(reason, "strokes") }),
    };
    profile["tilt"] = json!({ "level": unavailable("no_tilt_channel", "strokes") });
    profile["math"] = json!({ "habits": unavailable("no_formula_ink", "samples") });
    profile
}
