//! Cursive z probe (local diagnosis, synthetic ink only).
//!
//! Writes short formulas holding `z` with the formula engine in every hand
//! and reads them with one or more stroke models. Prints one aggregate row
//! per model, hand and engine variant of `z`: the corpus split of the hand
//! (shuffle of `FrenchHand::ALL` with the corpus `split_seed`), lines read,
//! exact first readings, `z` kept in the first reading, the most frequent
//! first labels of the `z` strokes, the mean context-model score of `z`,
//! `J`, `s` and `I` for those strokes, and the shape of the drawn `z`: depth
//! below the baseline in digit heights, self-crossings of its pen path and
//! the height of its pen end above the baseline (negative below).
//!
//! With `--inkml FILE`, it instead prints, for every symbol of the first
//! reading of that file, the eight best context-model labels of its strokes
//! with their scores and the same shape measures. Use it on local files
//! only; it writes no ink.
//!
//! cargo run --release -p inkcommons-synth --example z_probe -- \
//!     NAME=PAIRS_DIR,CONTEXT_DIR... [--prior FILE WEIGHT] [--seeds N] \
//!     [--split-seed N] [--inkml FILE]
use inkcommons_cursive::{layout_formula_latex, FormulaOptions, FrenchHand};
use inkcommons_math::Symbol;
use inkcommons_recognizer::math_parse::{recognize_n_checked, Rescoring};
use inkcommons_recognizer::math_prior::LatexPrior;
use inkcommons_recognizer::symbol_mlp::{StrokeModel, SymbolMlp};
use inkcommons_recognizer::{Ink, Model, Point, Stroke};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const FORMULAS: &[&str] = &[
    "z ( t ) = 2 t - 1",
    "z = 2",
    "x + y + z = 3",
    "z ^ { 2 } + 1",
    "2 z - 1 = 0",
    "f ( z ) = z + 1",
];

fn load(dir: &str, name: &str) -> SymbolMlp {
    let w = fs::read(Path::new(dir).join(format!("{name}.safetensors"))).unwrap();
    let a = fs::read(Path::new(dir).join(format!("{name}.alphabet.txt"))).unwrap();
    SymbolMlp::from_bytes(&w, &a).unwrap()
}

/// A formula written by the engine, engine units, y down.
struct Written {
    strokes: Vec<Vec<(f32, f32)>>,
    /// The symbol index of each stroke.
    owner: Vec<u32>,
    labels: Vec<String>,
    /// The engine variant of each symbol.
    variants: Vec<u8>,
}

fn write(latex: &str, seed: u64, hand: FrenchHand) -> Written {
    let options = FormulaOptions {
        hand,
        ..FormulaOptions::default()
    };
    let g = layout_formula_latex(latex, seed, &options).unwrap();
    let mut strokes: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut owner = Vec::new();
    for p in &g.points {
        if p.pen_down == 0 || strokes.is_empty() {
            strokes.push(Vec::new());
            owner.push(p.letter);
        }
        strokes.last_mut().unwrap().push((p.x as f32, p.y as f32));
    }
    Written {
        strokes,
        owner,
        labels: g.symbols.iter().map(|s| s.label.clone()).collect(),
        variants: g.symbols.iter().map(|s| s.variant).collect(),
    }
}

fn ink_of(strokes: &[Vec<(f32, f32)>]) -> Ink {
    Ink {
        strokes: strokes
            .iter()
            .map(|s| Stroke {
                points: s.iter().map(|&(x, y)| Point::new(x, y)).collect(),
            })
            .collect(),
    }
}

/// Number of crossings between non-adjacent segments of one pen path.
fn self_crossings(path: &[(f32, f32)]) -> usize {
    let side = |p: (f32, f32), q: (f32, f32), r: (f32, f32)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    let mut n = 0;
    for i in 0..path.len().saturating_sub(1) {
        for j in i + 2..path.len().saturating_sub(1) {
            let (a, b, c, d) = (path[i], path[i + 1], path[j], path[j + 1]);
            if side(a, b, c) * side(a, b, d) < 0. && side(c, d, a) * side(c, d, b) < 0. {
                n += 1;
            }
        }
    }
    n
}

/// Depth of the strokes below a baseline and height of their last point
/// above it, in units of `unit`, and their self-crossings.
fn shape(strokes: &[&Vec<(f32, f32)>], baseline: f32, unit: f32) -> (f32, usize, f32) {
    let bottom = strokes
        .iter()
        .flat_map(|s| s.iter().map(|p| p.1))
        .fold(f32::MIN, f32::max);
    let crossings = strokes.iter().map(|s| self_crossings(s)).sum();
    let end = strokes
        .last()
        .and_then(|s| s.last())
        .map_or(f32::NAN, |p| p.1);
    (
        (bottom - baseline) / unit,
        crossings,
        (baseline - end) / unit,
    )
}

/// Baseline and height of the digits of a written line: medians of their
/// bottoms and heights.
fn digit_metrics(strokes: &[Vec<(f32, f32)>], owner: &[u32], labels: &[String]) -> (f32, f32) {
    let mut bottoms = Vec::new();
    let mut heights = Vec::new();
    for (k, label) in labels.iter().enumerate() {
        if !label.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let ys: Vec<f32> = strokes
            .iter()
            .zip(owner)
            .filter(|(_, o)| **o as usize == k)
            .flat_map(|(s, _)| s.iter().map(|p| p.1))
            .collect();
        let (y0, y1) = (
            ys.iter().copied().fold(f32::MAX, f32::min),
            ys.iter().copied().fold(f32::MIN, f32::max),
        );
        bottoms.push(y1);
        heights.push(y1 - y0);
    }
    let median = |mut v: Vec<f32>| {
        v.sort_by(f32::total_cmp);
        v.get(v.len() / 2).copied().unwrap_or(f32::NAN)
    };
    (median(bottoms), median(heights))
}

/// Aggregates of one model, hand and variant.
#[derive(Default)]
struct Row {
    lines: usize,
    exact: usize,
    kept: usize,
    zs: usize,
    firsts: BTreeMap<String, usize>,
    p: [f64; 4],
    depth: f64,
    crossings: usize,
    end: f64,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut models = Vec::new();
    let (mut prior, mut weight, mut seeds, mut split_seed, mut inkml) =
        (None, 0.25f32, 8u64, 1729u64, None);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--prior" => {
                prior = Some(
                    LatexPrior::from_text(&fs::read_to_string(&args[i + 1]).unwrap()).unwrap(),
                );
                weight = args[i + 2].parse().unwrap();
                i += 3;
            }
            "--seeds" => {
                seeds = args[i + 1].parse().unwrap();
                i += 2;
            }
            "--split-seed" => {
                split_seed = args[i + 1].parse().unwrap();
                i += 2;
            }
            "--inkml" => {
                inkml = Some(args[i + 1].clone());
                i += 2;
            }
            spec => {
                let (name, dirs) = spec.split_once('=').unwrap();
                let (p, c) = dirs.split_once(',').unwrap();
                let model = StrokeModel::new(load(p, "pairs"), load(c, "context")).unwrap();
                models.push((name.to_string(), model));
                i += 1;
            }
        }
    }
    let id = Model {
        id: "inkcommons-math-stroke-model".into(),
        version: "probe".into(),
    };
    let rescoring = prior.as_ref().map(|prior| Rescoring { prior, weight });
    let index = |l: &str| Symbol::from_latex(l).unwrap().index();
    let watched = ["z", "J", "s", "I"].map(index);

    if let Some(file) = inkml {
        let ink = inkcommons_inkml::read(&fs::read_to_string(file).unwrap())
            .unwrap()
            .ink;
        let all: Vec<u32> = (0..ink.strokes.len() as u32).collect();
        let paths: Vec<Vec<(f32, f32)>> = ink
            .strokes
            .iter()
            .map(|s| s.points.iter().map(|p| (p.x, p.y)).collect())
            .collect();
        for (name, model) in &models {
            let r = recognize_n_checked(model, &ink, &all, &id, 5, rescoring.as_ref(), None, None)
                .unwrap();
            let best = &r.candidates[0];
            println!("{name}\tfirst reading\t{}", best.latex);
            let (scale, _) = model.score_pairs(&ink, &all).unwrap();
            let mut labels = Vec::new();
            let mut owner = vec![u32::MAX; paths.len()];
            for (k, s) in best.symbols.iter().enumerate() {
                labels.push(s.label.clone());
                for span in &s.ink {
                    owner[span.stroke as usize] = k as u32;
                }
            }
            let (baseline, digit) = digit_metrics(&paths, &owner, &labels);
            for (k, s) in best.symbols.iter().enumerate() {
                let sym: Vec<u32> = s.ink.iter().map(|span| span.stroke).collect();
                let p = model.score_symbol(&ink, &all, &sym, scale).unwrap();
                let mut ranked: Vec<(usize, f32)> = p.iter().copied().enumerate().collect();
                ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
                let top: Vec<String> = ranked
                    .iter()
                    .take(8)
                    .map(|&(c, v)| format!("{}:{v:.4}", Symbol::from_index(c).unwrap().latex()))
                    .collect();
                let own: Vec<&Vec<(f32, f32)>> = sym.iter().map(|&t| &paths[t as usize]).collect();
                let (depth, crossings, end) = shape(&own, baseline, digit);
                let watched: Vec<String> =
                    watched.iter().map(|&c| format!("{:.4}", p[c])).collect();
                println!(
                    "{name}\tsymbol {k}\t{}\tstrokes {sym:?}\tdepth {depth:.2}\tcrossings {crossings}\tend {end:.2}\tz,J,s,I {}\t{}",
                    s.label,
                    watched.join(","),
                    top.join(" ")
                );
            }
        }
        return;
    }

    let mut hands = FrenchHand::ALL;
    fastrand::Rng::with_seed(split_seed).shuffle(&mut hands);
    let split = |hand: FrenchHand| match hands.iter().position(|h| *h == hand).unwrap() {
        0..=7 => "train",
        8 => "valid",
        _ => "test",
    };
    println!("model\thand\tsplit\tz_variant\tlines\texact\tz_kept\tz_first_labels\tp_z\tp_J\tp_s\tp_I\tz_depth\tz_crossings\tz_end");
    for (name, model) in &models {
        for hand in FrenchHand::ALL {
            let mut rows: BTreeMap<u8, Row> = BTreeMap::new();
            for latex in FORMULAS {
                for seed in 0..seeds {
                    let w = write(latex, 100 + seed, hand);
                    let Some(z) = w.labels.iter().position(|l| l == "z") else {
                        continue;
                    };
                    let row = rows.entry(w.variants[z]).or_default();
                    let ink = ink_of(&w.strokes);
                    let all: Vec<u32> = (0..ink.strokes.len() as u32).collect();
                    let (scale, _) = model.score_pairs(&ink, &all).unwrap();
                    let (baseline, digit) = digit_metrics(&w.strokes, &w.owner, &w.labels);
                    let r = recognize_n_checked(
                        model,
                        &ink,
                        &all,
                        &id,
                        5,
                        rescoring.as_ref(),
                        None,
                        None,
                    )
                    .unwrap();
                    let best = &r.candidates[0];
                    row.lines += 1;
                    let expected = latex.split_whitespace().collect::<Vec<_>>().join(" ");
                    row.exact += usize::from(best.latex == expected);
                    for (k, label) in w.labels.iter().enumerate() {
                        if label != "z" {
                            continue;
                        }
                        let sym: Vec<u32> = (0..w.owner.len() as u32)
                            .filter(|&s| w.owner[s as usize] as usize == k)
                            .collect();
                        let scores = model.score_symbol(&ink, &all, &sym, scale).unwrap();
                        for (acc, &c) in row.p.iter_mut().zip(&watched) {
                            *acc += f64::from(scores[c]);
                        }
                        let own: Vec<&Vec<(f32, f32)>> =
                            sym.iter().map(|&t| &w.strokes[t as usize]).collect();
                        let (d, c, e) = shape(&own, baseline, digit);
                        if d.is_finite() && e.is_finite() {
                            row.depth += f64::from(d);
                            row.end += f64::from(e);
                        }
                        row.crossings += c;
                        row.zs += 1;
                        // First label given to the first stroke of this z.
                        let got = best
                            .symbols
                            .iter()
                            .find(|s| s.ink.iter().any(|span| span.stroke == sym[0]))
                            .map_or("-".to_string(), |s| s.label.clone());
                        row.kept += usize::from(got == "z");
                        *row.firsts.entry(got).or_default() += 1;
                    }
                }
            }
            for (variant, row) in rows {
                let mut firsts: Vec<(&String, &usize)> = row.firsts.iter().collect();
                firsts.sort_by(|a, b| b.1.cmp(a.1));
                let firsts: Vec<String> = firsts
                    .iter()
                    .take(4)
                    .map(|(l, n)| format!("{l}:{n}"))
                    .collect();
                let n = row.zs.max(1) as f64;
                println!(
                    "{name}\t{}\t{}\t{variant}\t{}\t{}\t{}/{}\t{}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{:.2}\t{:.1}\t{:.2}",
                    hand.name(),
                    split(hand),
                    row.lines,
                    row.exact,
                    row.kept,
                    row.zs,
                    firsts.join(" "),
                    row.p[0] / n,
                    row.p[1] / n,
                    row.p[2] / n,
                    row.p[3] / n,
                    row.depth / n,
                    row.crossings as f64 / n,
                    row.end / n
                );
            }
        }
    }
}
