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
//! cargo run --release -p inkcommons-synth --example t_probe -- \
//!     NAME=PAIRS_DIR,CONTEXT_DIR... [--prior FILE WEIGHT] [--seeds N] \
//!     [--split-seed N]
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
