//! Synthetic t probe (M8.18, synthetic ink only).
//!
//! Writes short parametric rows `v(t) = …` and their `v(s) = …` controls
//! with the formula engine in the validation and test hands of the corpus
//! split, once with the engine's t and once with the joined-bar t
//! (`FormulaOptions::joined_t`), and reads them with one or more stroke
//! models. Prints one aggregate row per model, hand, form and parameter:
//! the corpus split of the hand (shuffle of `FrenchHand::ALL` with the
//! corpus `split_seed`), lines read, exact first readings, the parameter
//! kept in the first reading, and the most frequent first labels of its
//! first stroke. It reads no real ink and writes no ink.
//!
//! The formula engine alone writes these t the same in every hand: this mode
//! varies only by seed. With `--corpus DIR`, the probe instead reads the
//! pages of an `inksynth math` corpus (data/synth/math-m818-probe.toml: the
//! writer draws, augmentation and realism of training, 64 writers per hand),
//! split by split (`--splits valid,test`, the default). For every watched
//! symbol of the truth (`--symbols t,s`) it takes the label the first
//! reading gives to the first stroke of that symbol. It prints two tables:
//! per model, hand, split, form (`joined` or `engine`, from the page's
//! `t_joined` record) and symbol, the share kept with a 95 % interval from
//! resampling writers (`--draws N`, seed 818) and the most frequent labels;
//! then per model, hand, symbol and engine variant, the counts kept and the
//! labels. With two models or more, a third table gives, per model after the
//! first, the gain in share kept over the first model with a 95 % paired
//! interval: the same writers are drawn for both. Use it on synthetic
//! corpora only.
//!
//! cargo run --release -p inkcommons-synth --example t_probe -- \
//!     NAME=PAIRS_DIR,CONTEXT_DIR... [--prior FILE WEIGHT] [--seeds N] \
//!     [--split-seed N] [--corpus DIR [--splits valid,test] [--symbols t,s] \
//!     [--draws N]]
use inkcommons_cursive::{layout_formula_latex, FormulaOptions, FrenchHand};
use inkcommons_recognizer::math_parse::{recognize_n_checked, Rescoring};
use inkcommons_recognizer::math_prior::LatexPrior;
use inkcommons_recognizer::symbol_mlp::{StrokeModel, SymbolMlp};
use inkcommons_recognizer::{Ink, Model, Point, Stroke};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Rows in `t`; each is also read with `s` in place of `t`.
const FORMULAS: &[&str] = &[
    "x ( t ) = 2 t + 1",
    "y ( t ) = t ^ { 2 } - 3",
    "z ( t ) = 4 - t",
    "x ( t ) = 3 t",
    "y ( t ) = \\frac { t } { 2 } + 1",
    "z ( t ) = t + 5",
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
}

fn write(latex: &str, seed: u64, hand: FrenchHand, joined_t: f64) -> Written {
    let options = FormulaOptions {
        hand,
        joined_t,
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

/// Aggregates of one model, hand, form and parameter.
#[derive(Default)]
struct Row {
    lines: usize,
    exact: usize,
    kept: usize,
    seen: usize,
    firsts: BTreeMap<String, usize>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut models = Vec::new();
    let (mut prior, mut weight, mut seeds, mut split_seed) = (None, 0.25f32, 8u64, 1729u64);
    let (mut corpus, mut splits, mut symbols, mut draws) =
        (None, "valid,test".to_string(), "t,s".to_string(), 2000usize);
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
            "--corpus" => {
                corpus = Some(args[i + 1].clone());
                i += 2;
            }
            "--splits" => {
                splits = args[i + 1].clone();
                i += 2;
            }
            "--symbols" => {
                symbols = args[i + 1].clone();
                i += 2;
            }
            "--draws" => {
                draws = args[i + 1].parse().unwrap();
                i += 2;
            }
            "--split-seed" => {
                split_seed = args[i + 1].parse().unwrap();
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
    if let Some(dir) = corpus {
        let splits: Vec<&str> = splits.split(',').collect();
        let symbols: Vec<&str> = symbols.split(',').collect();
        read_corpus(
            &models,
            &id,
            rescoring.as_ref(),
            Path::new(&dir),
            &splits,
            &symbols,
            draws,
        );
        return;
    }

    let mut hands = FrenchHand::ALL;
    fastrand::Rng::with_seed(split_seed).shuffle(&mut hands);
    // Validation and test hands only: the training hands are seen in training.
    let probed: Vec<(FrenchHand, &str)> = hands
        .iter()
        .enumerate()
        .filter_map(|(k, &h)| match k {
            0..=7 => None,
            8 => Some((h, "valid")),
            _ => Some((h, "test")),
        })
        .collect();
    println!("model\thand\tsplit\tform\tparameter\tlines\texact\tkept\tfirst_labels");
    for (name, model) in &models {
        for &(hand, split) in &probed {
            for (form, joined_t) in [("engine", 0.), ("joined", 1.)] {
                for parameter in ["t", "s"] {
                    let mut row = Row::default();
                    for formula in FORMULAS {
                        let latex = formula
                            .split_whitespace()
                            .map(|w| if w == "t" { parameter } else { w })
                            .collect::<Vec<_>>()
                            .join(" ");
                        for seed in 0..seeds {
                            let w = write(&latex, 100 + seed, hand, joined_t);
                            let ink = ink_of(&w.strokes);
                            let all: Vec<u32> = (0..ink.strokes.len() as u32).collect();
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
                                if *label != parameter {
                                    continue;
                                }
                                let first = w.owner.iter().position(|&o| o as usize == k).unwrap();
                                row.seen += 1;
                                // First label given to the first stroke of this symbol.
                                let got = best
                                    .symbols
                                    .iter()
                                    .find(|s| {
                                        s.ink.iter().any(|span| span.stroke as usize == first)
                                    })
                                    .map_or("-".to_string(), |s| s.label.clone());
                                row.kept += usize::from(got == parameter);
                                *row.firsts.entry(got).or_default() += 1;
                            }
                        }
                    }
                    let mut firsts: Vec<(&String, &usize)> = row.firsts.iter().collect();
                    firsts.sort_by(|a, b| b.1.cmp(a.1));
                    let firsts: Vec<String> = firsts
                        .iter()
                        .take(4)
                        .map(|(l, n)| format!("{l}:{n}"))
                        .collect();
                    println!(
                        "{name}\t{}\t{split}\t{form}\t{parameter}\t{}\t{}\t{}/{}\t{}",
                        hand.name(),
                        row.lines,
                        row.exact,
                        row.kept,
                        row.seen,
                        firsts.join(" ")
                    );
                }
            }
        }
    }
}

/// Hand, split, form and symbol.
type Cell<'a> = (&'a str, &'a str, &'a str, &'a str);

/// One watched truth symbol of a corpus line: its writer, form, variant and
/// the label of its first stroke in the first reading.
struct Seen {
    hand: String,
    split: String,
    writer: String,
    form: &'static str,
    symbol: String,
    variant: u8,
    got: String,
}

/// Read the maths regions of the pages of `splits` and print the two tables.
fn read_corpus(
    models: &[(String, StrokeModel)],
    id: &Model,
    rescoring: Option<&Rescoring>,
    dir: &Path,
    splits: &[&str],
    symbols: &[&str],
    draws: usize,
) {
    let mut every: Vec<Vec<Seen>> = Vec::new();
    for (name, model) in models {
        let mut seen: Vec<Seen> = Vec::new();
        // Lines and exact first readings per hand, split and form.
        let mut lines: BTreeMap<(String, String, &str), (usize, usize)> = BTreeMap::new();
        for split in splits {
            let index = fs::read_to_string(dir.join(split).join("index.jsonl")).unwrap();
            for row in index.lines() {
                let row: serde_json::Value = serde_json::from_str(row).unwrap();
                let path = dir.join(row["path"].as_str().unwrap());
                let hand = row["hand"].as_str().unwrap().to_string();
                let writer = row["writer"].as_str().unwrap().to_string();
                let xml = fs::read_to_string(&path).unwrap();
                let (doc, annotation) = inkcommons_inkml::math::read(&xml).unwrap();
                let source: serde_json::Value =
                    serde_json::from_str(doc.annotation("source").unwrap()).unwrap();
                let form = if source["t_joined"].as_bool() == Some(true) {
                    "joined"
                } else {
                    "engine"
                };
                // Engine variants of the formula lines, in region order.
                let variants: Vec<Vec<u8>> = source["lines"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|l| l.get("latex").is_some())
                    .map(|l| {
                        l["variants"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|v| v.as_u64().unwrap() as u8)
                            .collect()
                    })
                    .collect();
                for (r, region) in annotation.unwrap().regions.iter().enumerate() {
                    let truth = region.truth.as_ref().unwrap();
                    // The region alone, so that stroke indices are local.
                    let ink = Ink {
                        strokes: region
                            .strokes
                            .iter()
                            .map(|&s| doc.ink.strokes[s as usize].clone())
                            .collect(),
                    };
                    let all: Vec<u32> = (0..ink.strokes.len() as u32).collect();
                    let reading =
                        recognize_n_checked(model, &ink, &all, id, 5, rescoring, None, None)
                            .unwrap();
                    let best = &reading.candidates[0];
                    let cell = lines
                        .entry((hand.clone(), split.to_string(), form))
                        .or_default();
                    cell.0 += 1;
                    cell.1 += usize::from(best.latex == truth.latex);
                    for (k, symbol) in truth.symbols.iter().enumerate() {
                        if !symbols.contains(&symbol.label.as_str()) {
                            continue;
                        }
                        let first = symbol.ink.iter().map(|span| span.stroke).min().unwrap();
                        let got = best
                            .symbols
                            .iter()
                            .find(|s| s.ink.iter().any(|span| span.stroke == first))
                            .map_or("-".to_string(), |s| s.label.clone());
                        seen.push(Seen {
                            hand: hand.clone(),
                            split: split.to_string(),
                            writer: writer.clone(),
                            form,
                            symbol: symbol.label.clone(),
                            variant: variants[r].get(k).copied().unwrap_or(u8::MAX),
                            got,
                        });
                    }
                }
            }
        }
        println!("model\thand\tsplit\tform\tlines\texact");
        for ((hand, split, form), (n, exact)) in &lines {
            println!("{name}\t{hand}\t{split}\t{form}\t{n}\t{exact}");
        }
        println!();
        println!("model\thand\tsplit\tform\tsymbol\twriters\tkept\tshare\tlow95\thigh95\tlabels");
        let mut cells: BTreeMap<(&str, &str, &str, &str), Vec<&Seen>> = BTreeMap::new();
        for s in &seen {
            cells
                .entry((s.hand.as_str(), s.split.as_str(), s.form, s.symbol.as_str()))
                .or_default()
                .push(s);
        }
        for ((hand, split, form, symbol), items) in &cells {
            let (kept, total, writers, low, high) = interval(items, draws);
            println!(
                "{name}\t{hand}\t{split}\t{form}\t{symbol}\t{writers}\t{kept}/{total}\t{:.3}\t{low:.3}\t{high:.3}\t{}",
                kept as f64 / total as f64,
                labels(items)
            );
        }
        println!();
        println!("model\thand\tsymbol\tvariant\tkept\tlabels");
        let mut cells: BTreeMap<(&str, &str, u8), Vec<&Seen>> = BTreeMap::new();
        for s in &seen {
            cells
                .entry((s.hand.as_str(), s.symbol.as_str(), s.variant))
                .or_default()
                .push(s);
        }
        for ((hand, symbol, variant), items) in &cells {
            let kept = items.iter().filter(|s| s.got == s.symbol).count();
            println!(
                "{name}\t{hand}\t{symbol}\t{variant}\t{kept}/{}\t{}",
                items.len(),
                labels(items)
            );
        }
        println!();
        every.push(seen);
    }
    // Every model reads the same symbols in the same order: compare each
    // with the first, writers drawn once per draw for both.
    if every.len() > 1 {
        println!("model\treference\thand\tsplit\tform\tsymbol\tgain\tlow95\thigh95");
        let reference = &every[0];
        for (k, seen) in every.iter().enumerate().skip(1) {
            let mut cells: BTreeMap<Cell, Vec<(&Seen, &Seen)>> = BTreeMap::new();
            for (a, b) in reference.iter().zip(seen) {
                cells
                    .entry((a.hand.as_str(), a.split.as_str(), a.form, a.symbol.as_str()))
                    .or_default()
                    .push((a, b));
            }
            for ((hand, split, form, symbol), pairs) in &cells {
                let (gain, low, high) = paired(pairs, draws);
                println!(
                    "{}\t{}\t{hand}\t{split}\t{form}\t{symbol}\t{gain:.3}\t{low:.3}\t{high:.3}",
                    models[k].0, models[0].0
                );
            }
        }
        println!();
    }
}

/// The gain in share kept of the second reading over the first, and the
/// 2.5 % and 97.5 % quantiles of that gain when writers are drawn with
/// replacement (`draws` times, seed 818), the same writers for both.
fn paired(pairs: &[(&Seen, &Seen)], draws: usize) -> (f64, f64, f64) {
    // Per writer: kept by the first reading, kept by the second, symbols.
    let mut by_writer: BTreeMap<&str, (usize, usize, usize)> = BTreeMap::new();
    for (a, b) in pairs {
        let w = by_writer.entry(a.writer.as_str()).or_default();
        w.0 += usize::from(a.got == a.symbol);
        w.1 += usize::from(b.got == b.symbol);
        w.2 += 1;
    }
    let writers: Vec<(usize, usize, usize)> = by_writer.into_values().collect();
    let gain = |ws: &mut dyn Iterator<Item = (usize, usize, usize)>| {
        let (mut a, mut b, mut n) = (0, 0, 0);
        for w in ws {
            a += w.0;
            b += w.1;
            n += w.2;
        }
        (b as f64 - a as f64) / n.max(1) as f64
    };
    let total = gain(&mut writers.iter().copied());
    let mut rng = fastrand::Rng::with_seed(818);
    let mut gains: Vec<f64> = (0..draws)
        .map(|_| gain(&mut (0..writers.len()).map(|_| writers[rng.usize(..writers.len())])))
        .collect();
    gains.sort_by(f64::total_cmp);
    let q = |p: f64| gains[((p * draws as f64) as usize).min(draws - 1)];
    (total, q(0.025), q(0.975))
}

/// The six most frequent labels given to the symbols.
fn labels(items: &[&Seen]) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for s in items {
        *counts.entry(s.got.as_str()).or_default() += 1;
    }
    let mut counts: Vec<(&str, usize)> = counts.into_iter().collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    counts
        .iter()
        .take(6)
        .map(|(l, n)| format!("{l}:{n}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Kept count, total, writers, and the 2.5 % and 97.5 % quantiles of the
/// share kept when writers are drawn with replacement (`draws` times, seed
/// 818), each drawn writer bringing all its symbols.
fn interval(items: &[&Seen], draws: usize) -> (usize, usize, usize, f64, f64) {
    let mut by_writer: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for s in items {
        let w = by_writer.entry(s.writer.as_str()).or_default();
        w.0 += usize::from(s.got == s.symbol);
        w.1 += 1;
    }
    let writers: Vec<(usize, usize)> = by_writer.into_values().collect();
    let kept = writers.iter().map(|w| w.0).sum();
    let total = writers.iter().map(|w| w.1).sum();
    let mut rng = fastrand::Rng::with_seed(818);
    let mut shares: Vec<f64> = (0..draws)
        .map(|_| {
            let (mut k, mut n) = (0, 0);
            for _ in 0..writers.len() {
                let w = writers[rng.usize(..writers.len())];
                k += w.0;
                n += w.1;
            }
            k as f64 / n.max(1) as f64
        })
        .collect();
    shares.sort_by(f64::total_cmp);
    let q = |p: f64| shares[((p * draws as f64) as usize).min(draws - 1)];
    (kept, total, writers.len(), q(0.025), q(0.975))
}
