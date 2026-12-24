//! Looking at sampled writers (M2.12): a contact sheet and a diversity
//! measure, both on synthetic ink only.
//!
//! - `inksynth style-sheet` draws writers from one or more inksynth
//!   configurations and writes them as an SVG contact sheet.
//! - `inksynth style-diversity` writes the same fixed lines with many
//!   writers of each configuration, measures every line with the
//!   graphometry catalogue (`inkcommons_graphometry::style`, exact letter
//!   indices from the engine) and reports the between-writer spread of each
//!   measure, against the first configuration (the current engine) and,
//!   when a population file is given, against the PluColl training writers.
//!
//! Engine ink is written without the corpus augmentation (rotation, shear,
//! scale, resampling), so the spread is the writers' own.
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use inkcommons_cursive::{layout_french_hand, FrenchHand, PenPoint};
use inkcommons_graphometry::engine::ink_of;
use inkcommons_graphometry::style::{measure_line, AlignedLine};
use serde_json::{json, Value};
use sha2::Digest;

use crate::config::Config;
use crate::population::Population;
use crate::style;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Lines every writer writes for the diversity measure: French and
/// English, with ascenders, descenders, round letters and several words.
pub const LINES: [&str; 4] = [
    "le chat boit du lait dans la cuisine",
    "the quick brown fox jumps over a lazy dog",
    "quelques gros nuages gris",
    "happy hikers enjoy long walks",
];
/// What the contact sheet shows.
const SHEET: [&str; 2] = ["handwriting varies", "élève très âgé"];

/// Measures compared, with the matching key of a style profile.
const MEASURES: [(&str, &str); 14] = [
    ("slant", "word.slant"),
    ("ascender_ratio", "letter.ascender_ratio"),
    ("descender_ratio", "letter.descender_ratio"),
    ("letter_width", "word.letter_width"),
    ("word_gap", "word.gap"),
    ("height_cv", "letter.height_cv"),
    ("baseline_sd", "line.baseline_sd"),
    ("baseline_angle", "line.baseline_angle"),
    ("connection_rate", "stroke.connection_rate"),
    ("lift_before_round", "stroke.lift_before_round"),
    ("strokes_per_word", "stroke.strokes_per_word"),
    ("looped_ascenders", "letter.looped_ascenders"),
    ("speed", "kinematics.speed"),
    ("pause_ms", "kinematics.pause"),
];

/// A source of writers: an inksynth configuration with or without a style.
pub struct Pool<'a> {
    pub name: String,
    cfg: Config,
    hands: Vec<FrenchHand>,
    population: Option<&'a Population>,
}

impl<'a> Pool<'a> {
    pub fn new(name: &str, toml_text: &str, population: Option<&'a Population>) -> Result<Self> {
        let cfg: Config = toml::from_str(toml_text)?;
        cfg.validate()?;
        if cfg.style.as_ref().is_some_and(|s| s.needs_population()) && population.is_none() {
            return Err(format!("{name}: this style source needs --population FILE").into());
        }
        // The current engine's writers come from the training hands only.
        let hands = crate::assignments(cfg.split_seed)
            .into_iter()
            .filter(|(_, split)| *split == 0)
            .map(|(h, _)| h)
            .collect();
        Ok(Self {
            name: name.into(),
            population: population.filter(|_| cfg.style.is_some()),
            cfg,
            hands,
        })
    }

    /// Writer `i`'s ink of `text`, and a short description of the writer.
    pub fn write(&self, i: u64, text: &str) -> Result<(Vec<PenPoint>, String)> {
        let seed = (i + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ self.cfg.seed;
        if let Some(s) = &self.cfg.style {
            let w = style::draw(s, self.population, seed);
            let r = &w.record;
            let label = match r["sampler"].as_str() {
                Some("population") => format!("population group {}", r["group"]),
                _ => format!(
                    "{} {}",
                    r["hand"].as_str().unwrap_or(""),
                    r["connect_mode"].as_str().unwrap_or("")
                ),
            };
            return Ok((
                w.layout(text, seed)
                    .map_err(|e| format!("{text:?}: {e:?}"))?,
                label,
            ));
        }
        let hand = self.hands[i as usize % self.hands.len()];
        let writer = self.cfg.writer(seed);
        let pen = writer.pen(hand);
        let (french, width) = self
            .cfg
            .tablet
            .as_ref()
            .map(|t| crate::augment::style(t, seed))
            .unwrap_or_default();
        let mut points = layout_french_hand(text, seed, &pen, &french, hand)
            .map_err(|e| format!("{text:?}: {e:?}"))?;
        if self.cfg.tablet.is_some() {
            points.iter_mut().for_each(|p| p.x *= width);
        }
        Ok((points, hand.name().to_owned()))
    }
}

fn polylines(points: &[PenPoint], dx: f64, dy: f64, scale: f64) -> String {
    let mut out = String::new();
    let mut run = Vec::new();
    let flush = |run: &mut Vec<String>, out: &mut String| {
        if run.len() > 1 {
            out.push_str(&format!("<polyline points=\"{}\"/>", run.join(" ")));
        }
        run.clear();
    };
    // Points closer than a pixel to the last one kept add nothing visible.
    let mut last = (f64::NAN, f64::NAN);
    for (i, p) in points.iter().enumerate() {
        if p.pen_down == 0 {
            flush(&mut run, &mut out);
        }
        let (x, y) = (dx + p.x * scale, dy + p.y * scale);
        let end = points.get(i + 1).is_none_or(|q| q.pen_down == 0);
        if p.pen_down == 0 || end || (x - last.0).hypot(y - last.1) >= 1.0 {
            run.push(format!("{x:.1},{y:.1}"));
            last = (x, y);
        }
    }
    flush(&mut run, &mut out);
    out
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// An SVG contact sheet: one block per pool, one row per writer.
pub fn sheet(pools: &[Pool], writers: u64) -> Result<String> {
    let (scale, row, col) = (22.0, 64.0, 420.0);
    let mut body = String::new();
    let mut y = 24.0;
    for pool in pools {
        body.push_str(&format!(
            "<text x=\"8\" y=\"{y}\" font-weight=\"bold\">{}</text>",
            escape(&pool.name)
        ));
        y += 12.0;
        for i in 0..writers {
            let mut label = String::new();
            for (c, text) in SHEET.iter().enumerate() {
                let (points, l) = pool.write(i, text)?;
                label = l;
                let min_x = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
                let min_y = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
                body.push_str(&polylines(
                    &points,
                    150.0 + c as f64 * col - min_x * scale,
                    y + 6.0 - min_y * scale,
                    scale,
                ));
            }
            body.push_str(&format!(
                "<text x=\"8\" y=\"{}\" font-size=\"10\">{} {}</text>",
                y + 28.0,
                i + 1,
                escape(&label)
            ));
            y += row;
        }
        y += 12.0;
    }
    let width = 150.0 + SHEET.len() as f64 * col;
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{y}\" viewBox=\"0 0 {width} {y}\" font-family=\"sans-serif\">\
<rect width=\"100%\" height=\"100%\" fill=\"white\"/>\
<g fill=\"none\" stroke=\"#1f2a44\" stroke-width=\"1.3\" stroke-linecap=\"round\" stroke-linejoin=\"round\">{body}</g></svg>\n"
    ))
}

/// Mean of each measure per writer, over the fixed lines.
fn writer_measures(pool: &Pool, i: u64) -> Result<BTreeMap<&'static str, f64>> {
    let mut sums: BTreeMap<&'static str, (f64, usize)> = BTreeMap::new();
    for text in LINES {
        let (points, _) = pool.write(i, text)?;
        let (ink, letters) = ink_of(&points, 1.0);
        let Ok(line) = measure_line(&AlignedLine {
            ink: &ink,
            letters: &letters,
            text,
        }) else {
            continue;
        };
        let fields: BTreeMap<_, _> = line.fields().into_iter().collect();
        for (name, _) in MEASURES {
            let Some(mut v) = fields[name] else { continue };
            if name == "slant" {
                v = v.atan().to_degrees();
            }
            let e = sums.entry(name).or_default();
            e.0 += v;
            e.1 += 1;
        }
    }
    Ok(sums
        .into_iter()
        .map(|(k, (s, n))| (k, s / n as f64))
        .collect())
}

fn quantile(sorted: &[f64], q: f64) -> f64 {
    let pos = q * (sorted.len() - 1) as f64;
    let (lo, hi) = (pos.floor() as usize, pos.ceil() as usize);
    sorted[lo] + (sorted[hi] - sorted[lo]) * (pos - lo as f64)
}

fn spread(values: &[f64]) -> Value {
    let mut s = values.to_vec();
    s.sort_by(f64::total_cmp);
    let n = s.len() as f64;
    let mean = s.iter().sum::<f64>() / n;
    let sd = (s.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0).max(1.0)).sqrt();
    json!({ "writers": s.len(), "mean": mean, "sd": sd,
            "q05": quantile(&s, 0.05), "q95": quantile(&s, 0.95) })
}

/// Between-writer spread of every measure for every pool, the ratio of each
/// pool's sd to the first pool's, and their geometric mean over measures
/// (the diversity index; 1 is the first pool's diversity).
pub fn diversity(pools: &[Pool], writers: u64, population: Option<&Value>) -> Result<Value> {
    let mut per_pool = Vec::new();
    for pool in pools {
        let mut by_measure: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
        for i in 0..writers {
            for (k, v) in writer_measures(pool, i)? {
                by_measure.entry(k).or_default().push(v);
            }
        }
        per_pool.push(by_measure);
    }
    let sd = |v: &Value| v["sd"].as_f64().unwrap_or(f64::NAN);
    let mut table = serde_json::Map::new();
    let mut logs = vec![(0.0, 0usize); pools.len()];
    let mut coverage = vec![(0usize, 0usize); pools.len()];
    for (name, key) in MEASURES {
        let base = per_pool[0]
            .get(name)
            .filter(|v| v.len() > 1)
            .map(|v| spread(v));
        let real = population.and_then(|p| {
            let b = &p["measures"][key];
            (b["status"] == "ok").then(|| b["between"].clone())
        });
        let mut row = serde_json::Map::new();
        for (p, pool) in pools.iter().enumerate() {
            let Some(values) = per_pool[p].get(name).filter(|v| v.len() > 1) else {
                continue;
            };
            let mut s = spread(values);
            if let Some(b) = &base {
                let ratio = sd(&s) / sd(b);
                if ratio.is_finite() && ratio > 0.0 {
                    s["sd_ratio"] = json!(ratio);
                    logs[p].0 += ratio.ln();
                    logs[p].1 += 1;
                }
            }
            if let Some(r) = &real {
                // Does the pool's 5-95 % range reach the real writers' one?
                if let (Some(lo), Some(hi)) = (r["q05"].as_f64(), r["q95"].as_f64()) {
                    let covers =
                        s["q05"].as_f64().unwrap() <= lo && s["q95"].as_f64().unwrap() >= hi;
                    s["covers_plucoll_q05_q95"] = json!(covers);
                    coverage[p].0 += usize::from(covers);
                    coverage[p].1 += 1;
                }
            }
            row.insert(pool.name.clone(), s);
        }
        if let Some(r) = real {
            row.insert("plucoll-train-writers".into(), r);
        }
        table.insert(name.into(), Value::Object(row));
    }
    let index: serde_json::Map<String, Value> = pools
        .iter()
        .zip(&logs)
        .zip(&coverage)
        .map(|((pool, (sum, n)), (c, of))| {
            let gm = if *n > 0 {
                (sum / *n as f64).exp()
            } else {
                f64::NAN
            };
            (
                pool.name.clone(),
                json!({ "diversity_index": gm, "measures": n,
                                        "covers_plucoll": c, "of": of }),
            )
        })
        .collect();
    Ok(json!({
        "lines": LINES, "writers_per_pool": writers,
        "reference": pools[0].name,
        "index": index, "measures": table,
        "method": "graphometry LineStyle v1 per line, exact engine letter indices, mean per writer over the lines, no corpus augmentation",
    }))
}

/// Mean character error rate of every pool's writers on [`LINES`], read by a
/// recogniser (greedy): how legible each pool is to an existing model.
pub fn readability(
    pools: &[Pool],
    writers: u64,
    read: &dyn Fn(&inkcommons_recognizer::Ink) -> String,
) -> Result<Value> {
    let mut out = serde_json::Map::new();
    for pool in pools {
        let (mut edits, mut chars) = (0usize, 0usize);
        for i in 0..writers {
            for text in LINES {
                let (points, _) = pool.write(i, text)?;
                let (ink, _) = ink_of(&points, 1.0);
                let truth: Vec<char> = text.chars().collect();
                let hyp: Vec<char> = read(&ink).chars().collect();
                edits += inkcommons_recognizer::metrics::edit_distance(&truth, &hyp);
                chars += truth.len();
            }
        }
        out.insert(
            pool.name.clone(),
            json!({ "cer": edits as f64 / chars as f64, "chars": chars }),
        );
    }
    Ok(Value::Object(out))
}

struct Args {
    configs: Vec<PathBuf>,
    population: Option<PathBuf>,
    model: Option<PathBuf>,
    out: PathBuf,
    writers: u64,
}

fn parse(mut args: impl Iterator<Item = String>, writers: u64) -> Result<Args> {
    let usage = "inksynth style-sheet|style-diversity --config FILE [--config FILE ...] [--population FILE] [--model DIR] --out FILE [--writers N]";
    let (mut configs, mut population, mut model, mut out, mut writers) =
        (Vec::new(), None, None, None, writers);
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(usage);
        match flag.as_str() {
            "--config" => configs.push(PathBuf::from(value()?)),
            "--population" => population = Some(PathBuf::from(value()?)),
            "--model" => model = Some(PathBuf::from(value()?)),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--writers" => writers = value()?.parse()?,
            _ => return Err(usage.into()),
        }
    }
    if configs.is_empty() || writers < 2 {
        return Err(usage.into());
    }
    Ok(Args {
        configs,
        population,
        model,
        out: out.ok_or(usage)?,
        writers,
    })
}

fn pools<'a>(args: &Args, population: Option<&'a Population>) -> Result<Vec<Pool<'a>>> {
    args.configs
        .iter()
        .map(|path| {
            let name = Path::new(path)
                .file_stem()
                .map_or("pool".into(), |s| s.to_string_lossy().into_owned());
            Pool::new(&name, &fs::read_to_string(path)?, population)
        })
        .collect()
}

fn load(path: &Option<PathBuf>) -> Result<Option<(Population, Value)>> {
    path.as_ref()
        .map(|p| -> Result<_> {
            let bytes = fs::read(p)?;
            Ok((Population::read(&bytes)?, serde_json::from_slice(&bytes)?))
        })
        .transpose()
}

pub fn sheet_main(args: impl Iterator<Item = String>) -> Result<()> {
    let args = parse(args, 6)?;
    let population = load(&args.population)?;
    let svg = sheet(
        &pools(&args, population.as_ref().map(|p| &p.0))?,
        args.writers,
    )?;
    fs::write(&args.out, svg)?;
    println!("{}", args.out.display());
    Ok(())
}

pub fn diversity_main(args: impl Iterator<Item = String>) -> Result<()> {
    let args = parse(args, 48)?;
    let population = load(&args.population)?;
    let pools = pools(&args, population.as_ref().map(|p| &p.0))?;
    let mut report = diversity(&pools, args.writers, population.as_ref().map(|p| &p.1))?;
    report["population_sha256"] = json!(population.as_ref().map(|p| &p.0.sha256));
    if let Some(dir) = &args.model {
        let weights = fs::read(dir.join("model.safetensors"))?;
        let model = inkcommons_recognizer::CtcRecognizer::from_bytes(
            &weights,
            &fs::read(dir.join("model.alphabet.txt"))?,
        )?;
        let options = inkcommons_recognizer::Options::default();
        let read = |ink: &inkcommons_recognizer::Ink| {
            model
                .recognize_greedy(ink, &options)
                .ok()
                .and_then(|r| r.candidates.first().map(|c| c.text.clone()))
                .unwrap_or_default()
        };
        report["readability"] = readability(&pools, args.writers, &read)?;
        report["readability_model_sha256"] = json!(hex::encode(sha2::Sha256::digest(&weights)));
        for (name, v) in report["readability"].as_object().unwrap() {
            println!(
                "{name}: greedy CER of the model {:.3}",
                v["cer"].as_f64().unwrap_or(f64::NAN)
            );
        }
    }
    fs::write(&args.out, serde_json::to_string_pretty(&report)?)?;
    for (name, v) in report["index"].as_object().unwrap() {
        println!(
            "{name}: diversity index {:.2}, covers PluColl {}/{}",
            v["diversity_index"].as_f64().unwrap_or(f64::NAN),
            v["covers_plucoll"],
            v["of"]
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTROL: &str = include_str!("../../../data/synth/m212/control.toml");
    const RANDOM: &str = include_str!("../../../data/synth/m212/random.toml");

    #[test]
    fn the_random_prior_is_more_diverse_than_the_current_engine() {
        let pools = vec![
            Pool::new("control", CONTROL, None).unwrap(),
            Pool::new("random", RANDOM, None).unwrap(),
        ];
        let report = diversity(&pools, 16, None).unwrap();
        let control = report["index"]["control"]["diversity_index"]
            .as_f64()
            .unwrap();
        let random = report["index"]["random"]["diversity_index"]
            .as_f64()
            .unwrap();
        assert!((control - 1.0).abs() < 1e-9);
        assert!(random > 1.2, "{random}");
        // Same seed, same report.
        assert_eq!(report, diversity(&pools, 16, None).unwrap());
    }

    #[test]
    fn a_synthetic_population_draws_writers_and_a_sheet() {
        let value = crate::population::tests::synthetic_population();
        let population = Population::read(value.to_string().as_bytes()).unwrap();
        let mixture = RANDOM.replace(
            "source = \"random\"",
            "source = \"mixture\"\npopulation_share = 0.5",
        );
        let pools = vec![
            Pool::new("control", CONTROL, None).unwrap(),
            Pool::new(
                "population",
                &RANDOM.replace("\"random\"", "\"population\""),
                Some(&population),
            )
            .unwrap(),
            Pool::new("mixture", &mixture, Some(&population)).unwrap(),
        ];
        let svg = sheet(&pools, 3).unwrap();
        assert!(svg.starts_with("<svg") && svg.matches("<polyline").count() > 18);
        let report = diversity(&pools, 4, Some(&value)).unwrap();
        assert!(report["index"]["population"]["measures"].as_u64().unwrap() > 5);
        assert!(Pool::new("p", &RANDOM.replace("\"random\"", "\"population\""), None).is_err());
    }
}
