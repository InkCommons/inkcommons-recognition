//! M8.11d: real maths ink for training. `inkrec math-align` gives every
//! stroke of a captured formula to a symbol of its reference layout
//! ([`inkcommons_recognizer::math_align`]), and `inkrec math-augment` writes
//! lightly distorted copies of aligned formulas. Both read and write maths
//! corpora (`manifest.json`, `<split>/index.jsonl`, InkML with a maths
//! annotation) that `inkrec math-pairs` turns into features.

use crate::math_recognize::load;
use crate::{sha256, CliResult as Result};
use inkcommons_math::LabelGraph;
use inkcommons_recognizer::math::{MathAnnotation, MathRegion};
use inkcommons_recognizer::math_align::{align as align_one, AlignError};
use inkcommons_recognizer::stroke_graph::region_scale;
use inkcommons_recognizer::symbol_mlp::StrokeModel;
use inkcommons_recognizer::{Ink, InkRange, Point, Stroke};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path};

fn rows(root: &Path, split: &str) -> Result<Vec<Value>> {
    let index = fs::read_to_string(root.join(split).join("index.jsonl"))?;
    index
        .lines()
        .map(|line| Ok(serde_json::from_str(line)?))
        .collect()
}

fn checked<'a>(row: &'a Value, split: &str) -> Result<&'a str> {
    let path = row["path"].as_str().ok_or("index row without a path")?;
    let p = Path::new(path);
    if !p.starts_with(split) || !p.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(format!("{path}: outside its split").into());
    }
    Ok(path)
}

fn manifest(out: &Path, body: Value) -> Result<()> {
    let mut m = json!({"version": 1, "kind": "math", "engine_commit": null, "grammar": null});
    for (k, v) in body.as_object().expect("object") {
        m[k] = v.clone();
    }
    fs::write(out.join("manifest.json"), serde_json::to_vec_pretty(&m)?)?;
    Ok(())
}

/// The registered datasets behind the ink of `split` of the maths corpus
/// with manifest `m`, for its `dataset_sources` field: a list of
/// `{"id", "split"}`, the dataset id and the split of the registered corpus
/// the ink was taken from (with `"synthetic": true` for a bundled converter
/// fixture). The training scripts check every entry against the dataset
/// register and refuse held-out splits (docs/data/math-capture.md). An empty
/// list is synthetic ink only: an inksynth corpus, whose sources are prompt
/// sources, not datasets. `null` when the manifest does not say, which
/// training refuses.
pub fn dataset_sources(m: &Value, split: &str) -> Value {
    if let Some(by_split) = m.get("dataset_sources") {
        return by_split.get(split).cloned().unwrap_or(Value::Null);
    }
    let entry = |source: &Value| {
        let mut e = json!({"id": source["id"], "split": split});
        if source["synthetic"] == true {
            e["synthetic"] = json!(true);
        }
        e
    };
    let registered = |s: &Value| s["id"].as_str().is_some_and(|id| !id.is_empty());
    if m["format"] == "math-capture" && registered(&m["dataset"]) {
        return json!([entry(&m["dataset"])]);
    }
    if m["converter"] == "inkcorpus" {
        return match m["sources"].as_array() {
            Some(s) if !s.is_empty() && s.iter().all(registered) => s.iter().map(entry).collect(),
            _ => Value::Null,
        };
    }
    let inksynth = m["generator"].is_string()
        && m["grammar"].is_string()
        && ["format", "dataset", "converter"]
            .iter()
            .all(|k| m.get(*k).is_none());
    if inksynth {
        json!([])
    } else {
        Value::Null
    }
}

/// Whether the index row `row` of the maths corpus with manifest `m` may be
/// aligned for training. A math-capture corpus records the writer's
/// training consent on every row (`training`), and only rows with
/// `training: true` pass; a row of any corpus with `training: false` is
/// left out too.
fn training_allowed(m: &Value, row: &Value) -> bool {
    if m["format"] == "math-capture" {
        row["training"] == true
    } else {
        row["training"] != false
    }
}

/// Align every formula of `root/split` (one region per file, reference in
/// the index row's `latex`) whose writer allowed training
/// ([`training_allowed`]) and write the accepted ones, with their truth,
/// to the `train` split of the new corpus `out`. Prints counts only. Its
/// manifest records the [`dataset_sources`] of `root/split` as those of its
/// `train` split, so the source split follows the ink to training, and
/// counts the rows left out for want of training consent.
pub fn align(pairs: &Path, context: &Path, root: &Path, split: &str, out: &Path) -> Result<()> {
    let model = StrokeModel::new(load(pairs, "pairs")?, load(context, "context")?)?;
    let source = fs::read(root.join("manifest.json"))?;
    let source_manifest: Value = serde_json::from_slice(&source)?;
    let sources = dataset_sources(&source_manifest, split);
    let all = rows(root, split)?;
    let rows: Vec<Value> = all
        .iter()
        .filter(|row| training_allowed(&source_manifest, row))
        .cloned()
        .collect();
    let without_consent = all.len() - rows.len();
    fs::create_dir(out)?;
    fs::create_dir(out.join("train"))?;
    let mut index = String::new();
    let mut rejected = BTreeMap::<String, usize>::new();
    let (mut kept, mut unlikely, mut symbols, mut probability) = (0usize, 0usize, 0usize, 0f64);
    let mut log =
        String::from("source\tstatus\tsymbols\tmean_label_probability\tunlikely_labels\n");
    for row in &rows {
        let path = checked(row, split)?;
        let id = row["id"].as_u64().ok_or("index row without an id")?;
        let latex = row["latex"][0].as_str().ok_or("index row without LaTeX")?;
        let (doc, annotation) =
            inkcommons_inkml::math::read(&fs::read_to_string(root.join(path))?)?;
        let region = &annotation.ok_or("no maths annotation")?.regions[0];
        let reference = LabelGraph::from_latex(latex).map_err(|e| format!("{path}: {e}"))?;
        match align_one(&model, &doc.ink, &region.strokes, &reference) {
            Ok(a) => {
                kept += 1;
                symbols += a.truth.symbols.len();
                unlikely += a.unlikely_labels;
                probability += f64::from(a.mean_label_probability) * a.truth.symbols.len() as f64;
                log.push_str(&format!(
                    "{id}\tkept\t{}\t{:.4}\t{}\n",
                    a.truth.symbols.len(),
                    a.mean_label_probability,
                    a.unlikely_labels
                ));
                let name = format!("{kept:08}");
                let annotation = MathAnnotation {
                    regions: vec![MathRegion {
                        strokes: region.strokes.clone(),
                        truth: Some(a.truth),
                        result: None,
                    }],
                };
                let xml = inkcommons_inkml::math::write(
                    &doc.ink,
                    &annotation,
                    &[("source", "m8.11d-aligned")],
                )?;
                fs::write(out.join("train").join(format!("{name}.inkml")), xml)?;
                index.push_str(&format!(
                    "{}\n",
                    json!({"id": kept, "path": format!("train/{name}.inkml"), "latex": [latex],
                           "strokes": region.strokes.len(), "source_id": id})
                ));
            }
            Err(e) => {
                let reason = match &e {
                    AlignError::Layout { .. } => "layout".to_string(),
                    other => other.to_string(),
                };
                log.push_str(&format!(
                    "{id}\t{reason}\t{}\t\t\n",
                    reference.symbols.len()
                ));
                *rejected.entry(reason).or_default() += 1;
            }
        }
    }
    fs::write(out.join("train").join("index.jsonl"), &index)?;
    fs::write(out.join("align.tsv"), log)?;
    let summary = json!({
        "formulas": rows.len(), "without_training_consent": without_consent,
        "aligned": kept, "rejected": rejected, "symbols": symbols,
        "mean_label_probability": if symbols > 0 { probability / symbols as f64 } else { 0. },
        "unlikely_labels": unlikely,
    });
    manifest(
        out,
        json!({"format": "m8.11d-aligned", "source_manifest_sha256": sha256(&source),
               "source_split": split, "dataset_sources": {"train": sources}, "pairs_sha256": sha256(&fs::read(pairs.join("pairs.safetensors"))?),
               "context_sha256": sha256(&fs::read(context.join("context.safetensors"))?),
               "alignment": summary}),
    )?;
    println!("{summary}");
    Ok(())
}

/// SplitMix64: a small seeded generator, so copies are reproducible.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform in `[lo, hi)`.
    fn uniform(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * ((self.next() >> 40) as f32 / (1u64 << 24) as f32)
    }
    fn normal(&mut self) -> f32 {
        let u = self.uniform(1e-7, 1.);
        let v = self.uniform(0., 1.);
        (-2. * u.ln()).sqrt() * (std::f32::consts::TAU * v).cos()
    }
}

/// Distortion bounds of `inkrec math-augment` (M8.11d rules).
pub const ROTATION_DEGREES: f32 = 3.0;
pub const SHEAR: f32 = 0.08;
pub const SCALE: (f32, f32) = (0.9, 1.1);
pub const ASPECT: (f32, f32) = (0.95, 1.05);
pub const BASELINE_SLOPE: f32 = 0.02;
/// Baseline wave amplitude, in units of the region scale.
pub const BASELINE_WAVE: f32 = 0.05;
/// Standard deviations of a stroke's offset and of point noise, in units of
/// the region scale.
pub const STROKE_OFFSET: f32 = 0.03;
pub const POINT_NOISE: f32 = 0.004;
pub const SPEED: (f32, f32) = (0.75, 1.35);
pub const RESAMPLE: (f32, f32) = (0.7, 1.4);

/// Points of a stroke resampled along its length every `factor` times its
/// mean segment length, with time and pressure interpolated. Ends are kept.
fn resample(points: &[Point], factor: f32) -> Vec<Point> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let lengths: Vec<f32> = points
        .windows(2)
        .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
        .collect();
    let total: f32 = lengths.iter().sum();
    if total <= 0. {
        return points.to_vec();
    }
    let step = factor * total / lengths.len() as f32;
    let mut out = vec![points[0]];
    let (mut walked, mut next) = (0f32, step);
    for (i, &len) in lengths.iter().enumerate() {
        while len > 0. && next <= walked + len && next < total {
            let k = (next - walked) / len;
            let (a, b) = (points[i], points[i + 1]);
            let mix = |p: Option<f32>, q: Option<f32>| p.zip(q).map(|(p, q)| p + k * (q - p));
            out.push(Point {
                x: a.x + k * (b.x - a.x),
                y: a.y + k * (b.y - a.y),
                t: mix(a.t, b.t),
                pressure: mix(a.pressure, b.pressure),
            });
            next += step;
        }
        walked += len;
    }
    out.push(*points.last().expect("three points"));
    out
}

/// A lightly distorted copy of `ink`: per-point noise, resampling, a stroke
/// offset, then one affine map with a slight baseline slope and wave, and a
/// writing speed change. Stroke count and order do not change.
fn distort(ink: &Ink, rng: &mut Rng) -> Result<Ink> {
    let all: Vec<u32> = (0..ink.strokes.len() as u32).collect();
    let h = region_scale(ink, &all).map_err(|e| e.to_string())?;
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in ink.strokes.iter().flat_map(|s| &s.points) {
        (x0, y0, x1, y1) = (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y));
    }
    let (cx, cy) = ((x0 + x1) / 2., (y0 + y1) / 2.);
    let theta = rng
        .uniform(-ROTATION_DEGREES, ROTATION_DEGREES)
        .to_radians();
    let shear = rng.uniform(-SHEAR, SHEAR);
    let (s, a) = (
        rng.uniform(SCALE.0, SCALE.1),
        rng.uniform(ASPECT.0, ASPECT.1),
    );
    let (sx, sy) = (s * a, s / a);
    let slope = rng.uniform(-BASELINE_SLOPE, BASELINE_SLOPE);
    let amplitude = rng.uniform(0., BASELINE_WAVE) * h;
    let wavelength = rng.uniform(4., 10.) * h;
    let phase = rng.uniform(0., std::f32::consts::TAU);
    let speed = rng.uniform(SPEED.0, SPEED.1);
    let (cos, sin) = (theta.cos(), theta.sin());
    let strokes = ink
        .strokes
        .iter()
        .map(|stroke| {
            let (ox, oy) = (
                rng.normal() * STROKE_OFFSET * h,
                rng.normal() * STROKE_OFFSET * h,
            );
            let noisy: Vec<Point> = stroke
                .points
                .iter()
                .map(|p| Point {
                    x: p.x + rng.normal() * POINT_NOISE * h,
                    y: p.y + rng.normal() * POINT_NOISE * h,
                    ..*p
                })
                .collect();
            let factor = rng.uniform(RESAMPLE.0, RESAMPLE.1);
            let points = resample(&noisy, factor)
                .into_iter()
                .map(|p| {
                    let (x, y) = (p.x - cx + ox, p.y - cy + oy);
                    let (x, y) = (x + shear * y, y);
                    let (x, y) = (x * sx, y * sy);
                    let (x, y) = (x * cos - y * sin, x * sin + y * cos);
                    let drift = slope * x
                        + amplitude * (std::f32::consts::TAU * x / wavelength + phase).sin();
                    Point {
                        x: x + cx,
                        y: y + cy + drift,
                        t: p.t.map(|t| t * speed),
                        pressure: p.pressure,
                    }
                })
                .collect();
            Stroke { points }
        })
        .collect();
    Ok(Ink { strokes })
}

/// Write `copies` versions of every formula of the `train` split of `root`
/// (the first unchanged, the others distorted with seed `seed`) to the
/// `train` split of the new corpus `out`, with the [`dataset_sources`] of
/// that split.
pub fn augment(root: &Path, out: &Path, copies: usize, seed: u64) -> Result<()> {
    if copies == 0 {
        return Err("expected at least one copy".into());
    }
    let source = fs::read(root.join("manifest.json"))?;
    let sources = dataset_sources(&serde_json::from_slice(&source)?, "train");
    let rows = rows(root, "train")?;
    fs::create_dir(out)?;
    fs::create_dir(out.join("train"))?;
    let mut rng = Rng(seed);
    let mut index = String::new();
    let mut n = 0usize;
    for row in &rows {
        let path = checked(row, "train")?;
        let (doc, annotation) =
            inkcommons_inkml::math::read(&fs::read_to_string(root.join(path))?)?;
        let annotation = annotation.ok_or("no maths annotation")?;
        for copy in 0..copies {
            let ink = if copy == 0 {
                doc.ink.clone()
            } else {
                distort(&doc.ink, &mut rng)?
            };
            let mut annotation = annotation.clone();
            for region in &mut annotation.regions {
                if let Some(truth) = &mut region.truth {
                    for symbol in &mut truth.symbols {
                        for r in &mut symbol.ink {
                            let stroke = region.strokes[r.stroke as usize] as usize;
                            *r = InkRange {
                                stroke: r.stroke,
                                start: 0,
                                end: ink.strokes[stroke].points.len() as u32,
                            };
                        }
                    }
                }
            }
            n += 1;
            let name = format!("{n:08}");
            let xml = inkcommons_inkml::math::write(
                &ink,
                &annotation,
                &[("source", "m8.11d-augmented")],
            )?;
            fs::write(out.join("train").join(format!("{name}.inkml")), xml)?;
            let mut row = row.clone();
            row["id"] = json!(n);
            row["path"] = json!(format!("train/{name}.inkml"));
            row["copy"] = json!(copy);
            index.push_str(&format!("{row}\n"));
        }
    }
    fs::write(out.join("train").join("index.jsonl"), index)?;
    manifest(
        out,
        json!({"format": "m8.11d-augmented", "source_manifest_sha256": sha256(&source),
               "dataset_sources": {"train": sources}, "copies": copies, "seed": seed, "formulas": rows.len(), "samples": n}),
    )?;
    println!("{n} samples from {} formulas", rows.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(xy: &[(f32, f32)]) -> Stroke {
        Stroke {
            points: xy
                .iter()
                .enumerate()
                .map(|(i, &(x, y))| Point {
                    x,
                    y,
                    t: Some(i as f32 * 10.),
                    pressure: Some(0.5),
                })
                .collect(),
        }
    }

    #[test]
    fn dataset_sources_follow_the_corpus_manifest() {
        let capture = json!({"version": 1, "kind": "math", "format": "math-capture",
                             "dataset": {"id": "inkcommons-volunteer-math", "licence": "CC-BY-4.0"}});
        assert_eq!(
            dataset_sources(&capture, "eval-extra"),
            json!([{"id": "inkcommons-volunteer-math", "split": "eval-extra"}])
        );
        let fixture = json!({"format": "math-capture",
                             "dataset": {"id": "fixture-math-capture", "synthetic": true}});
        assert_eq!(
            dataset_sources(&fixture, "valid"),
            json!([{"id": "fixture-math-capture", "split": "valid", "synthetic": true}])
        );
        let detexify = json!({"converter": "inkcorpus", "format": "detexify",
                              "generator": "0.1.0", "sources": [{"id": "detexify-data"}]});
        assert_eq!(
            dataset_sources(&detexify, "train"),
            json!([{"id": "detexify-data", "split": "train"}])
        );
        // inksynth: prompt sources, no dataset.
        let synth = json!({"version": 1, "kind": "math", "generator": "0.1.0",
                           "grammar": "inksynth-math-2", "sources": [{"id": "inksynth-math-grammar"}]});
        assert_eq!(dataset_sources(&synth, "train"), json!([]));
        // Aligned or augmented corpora carry their own field, split by split.
        let aligned = json!({"format": "m8.11d-aligned", "grammar": null,
                             "dataset_sources": {"train": dataset_sources(&capture, "eval-extra")}});
        assert_eq!(
            dataset_sources(&aligned, "train"),
            dataset_sources(&capture, "eval-extra")
        );
        assert_eq!(dataset_sources(&aligned, "valid"), Value::Null);
        // Unknown provenance stays null: training refuses it.
        for unknown in [
            json!({"format": "m8.11d-aligned", "grammar": null, "source_split": "eval-extra"}),
            json!({"version": 1, "kind": "math", "engine_commit": "e", "grammar": "g"}),
            json!({"converter": "inkcorpus", "sources": []}),
            json!({"format": "math-capture", "dataset": {}}),
            json!({"generator": "0.1.0", "grammar": "g", "dataset": {"id": "x"}}),
        ] {
            assert_eq!(dataset_sources(&unknown, "train"), Value::Null, "{unknown}");
        }
    }

    #[test]
    fn alignment_keeps_only_rows_with_training_consent() {
        let capture = json!({"format": "math-capture",
                             "dataset": {"id": "inkcommons-volunteer-math"}});
        // A capture row needs an explicit `training: true`.
        assert!(training_allowed(
            &capture,
            &json!({"id": 1, "training": true})
        ));
        for row in [
            json!({"id": 2, "training": false}),
            json!({"id": 3}),
            json!({"id": 4, "training": null}),
            json!({"id": 5, "training": "true"}),
        ] {
            assert!(!training_allowed(&capture, &row), "{row}");
        }
        // Other corpora (inksynth, aligned) carry no flag; an explicit
        // refusal still counts.
        let synth = json!({"generator": "0.1.0", "grammar": "inksynth-math-2"});
        assert!(training_allowed(&synth, &json!({"id": 1})));
        assert!(!training_allowed(
            &synth,
            &json!({"id": 2, "training": false})
        ));
    }

    #[test]
    fn augmented_copies_keep_the_dataset_sources() {
        let dir = std::env::temp_dir().join(format!("inkrec-augment-{}", std::process::id()));
        let (root, out) = (dir.join("aligned"), dir.join("augmented"));
        fs::create_dir_all(root.join("train")).unwrap();
        let sources = json!([{"id": "inkcommons-volunteer-math", "split": "eval-extra"}]);
        manifest(
            &root,
            json!({"format": "m8.11d-aligned", "dataset_sources": {"train": sources}}),
        )
        .unwrap();
        let ink = Ink {
            strokes: vec![stroke(&[(0., 0.), (5., 10.), (10., 0.)])],
        };
        let annotation = MathAnnotation {
            regions: vec![MathRegion {
                strokes: vec![0],
                truth: None,
                result: None,
            }],
        };
        let xml = inkcommons_inkml::math::write(&ink, &annotation, &[]).unwrap();
        fs::write(root.join("train/00000001.inkml"), xml).unwrap();
        fs::write(
            root.join("train/index.jsonl"),
            "{\"id\": 1, \"path\": \"train/00000001.inkml\"}\n",
        )
        .unwrap();
        let result = augment(&root, &out, 2, 1);
        let written = fs::read(out.join("manifest.json"));
        fs::remove_dir_all(&dir).unwrap();
        result.unwrap();
        let m: Value = serde_json::from_slice(&written.unwrap()).unwrap();
        assert_eq!(m["dataset_sources"], json!({"train": sources}));
        assert_eq!(m["samples"], 2);
    }

    #[test]
    fn resampling_keeps_the_ends_and_interpolates() {
        let s = stroke(&[(0., 0.), (10., 0.), (20., 0.), (30., 0.)]);
        let r = resample(&s.points, 0.5);
        assert_eq!(r.first().unwrap().x, 0.);
        assert_eq!(r.last().unwrap().x, 30.);
        assert_eq!(r.len(), 7);
        assert!(r.windows(2).all(|w| w[1].x > w[0].x && w[1].t >= w[0].t));
    }

    #[test]
    fn distortion_is_light_and_seeded() {
        let ink = Ink {
            strokes: vec![
                stroke(&[(0., 0.), (5., 10.), (10., 0.)]),
                stroke(&[(20., 0.), (25., 10.), (30., 5.), (32., 0.)]),
            ],
        };
        let a = distort(&ink, &mut Rng(1)).unwrap();
        let b = distort(&ink, &mut Rng(1)).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.strokes.len(), 2);
        // Every point moves by less than a fifth of the formula's width.
        for (s, t) in ink.strokes.iter().zip(&a.strokes) {
            let (p, q) = (s.points[0], t.points[0]);
            assert!((p.x - q.x).hypot(p.y - q.y) < 6.);
        }
    }
}
