//! M8.16 x case probe (local diagnosis, synthetic ink only).
//!
//! Writes formulas holding `x` (or `X`) with the formula engine, scales
//! every `x` about the middle of its bottom edge by a factor, and reads them
//! with several stroke models. Prints one aggregate row per model, formula
//! group and factor: lines read, exact first readings, `x` read as `X` (or
//! `X` as `x`), and the mean share of the other case in the context model's
//! scores for the `x` strokes, `P(other) / (P(x) + P(X))`.
//!
//! cargo run --release -p inkcommons-synth --example x_case_probe -- \
//!     NAME=PAIRS_DIR,CONTEXT_DIR... --prior FILE WEIGHT [--seeds N]
use inkcommons_cursive::{layout_formula_latex, FormulaOptions, FrenchHand};
use inkcommons_math::Symbol;
use inkcommons_recognizer::math_parse::{recognize_n_checked, Rescoring};
use inkcommons_recognizer::math_prior::LatexPrior;
use inkcommons_recognizer::symbol_mlp::{StrokeModel, SymbolMlp};
use inkcommons_recognizer::{Ink, Model, Point, Stroke};
use std::fs;
use std::path::Path;

const GROUPS: &[(&str, &[&str])] = &[
    ("row", &["x = 1", "x = 2", "x + y = 3", "y = x + 2"]),
    ("next-to-digit", &["2 x = 4", "3 x + 1 = 7", "5 x - 2"]),
    ("next-to-letter", &["a x + b", "a x + b y = c", "k x"]),
    ("exponent", &["e ^ { x }", "2 ^ { x } = 8", "a ^ { x }"]),
    (
        "base-of-power",
        &["x ^ { 2 }", "x ^ { 3 } + 1", "x ^ { 2 } + x + 1"],
    ),
    (
        "fraction",
        &[
            "\\frac { x } { 2 }",
            "\\frac { 1 } { x + 1 }",
            "\\frac { x + 1 } { 3 }",
        ],
    ),
    ("upper", &["X = 1", "2 X + 1", "P ( X = 2 )"]),
];
const FACTORS: &[f32] = &[0.6, 0.8, 1.0, 1.2, 1.4, 1.6, 1.8];

fn load(dir: &str, name: &str) -> SymbolMlp {
    let w = fs::read(Path::new(dir).join(format!("{name}.safetensors"))).unwrap();
    let a = fs::read(Path::new(dir).join(format!("{name}.alphabet.txt"))).unwrap();
    SymbolMlp::from_bytes(&w, &a).unwrap()
}

/// Strokes, the symbol index of each stroke and the symbol labels.
type Written = (Vec<Vec<(f32, f32)>>, Vec<u32>, Vec<String>);

/// A formula written by the engine, engine units, y down.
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
    let labels = g.symbols.iter().map(|s| s.label.clone()).collect();
    (strokes, owner, labels)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut models = Vec::new();
    let (mut prior, mut weight, mut seeds, mut straight) = (None, 0.25f32, 8u64, false);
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
            "--straight" => {
                straight = true;
                i += 1;
            }
            "--seeds" => {
                seeds = args[i + 1].parse().unwrap();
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
    let (ix, iu) = (
        Symbol::from_latex("x").unwrap().index(),
        Symbol::from_latex("X").unwrap().index(),
    );
    println!(
        "model\tgroup\tfactor\tlines\texact\tcase_swapped\tmean_p_other_case\tx_to_digit_height"
    );
    for (name, model) in &models {
        for (group, formulas) in GROUPS {
            for &f in FACTORS {
                let (mut lines, mut exact, mut swapped, mut p_other, mut ratio, mut letters) =
                    (0usize, 0usize, 0usize, 0f64, 0f64, 0usize);
                for latex in *formulas {
                    for seed in 0..seeds {
                        let hand = FrenchHand::ALL[seed as usize % FrenchHand::ALL.len()];
                        let (mut strokes, mut owner, labels) = write(latex, 100 + seed, hand);
                        let target = if *group == "upper" { "X" } else { "x" };
                        // Scale each target symbol about the middle of its bottom edge.
                        for (k, label) in labels.iter().enumerate() {
                            if label != target {
                                continue;
                            }
                            let pts: Vec<(f32, f32)> = strokes
                                .iter()
                                .zip(&owner)
                                .filter(|(_, o)| **o as usize == k)
                                .flat_map(|(s, _)| s.iter().copied())
                                .collect();
                            let x0 = pts.iter().map(|p| p.0).fold(f32::MAX, f32::min);
                            let x1 = pts.iter().map(|p| p.0).fold(f32::MIN, f32::max);
                            let y1 = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max);
                            let y0 = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min);
                            let cx = (x0 + x1) / 2.;
                            if straight {
                                // Two straight strokes over the same box: a printed cross.
                                let first = owner.iter().position(|o| *o as usize == k).unwrap();
                                let count = owner.iter().filter(|o| **o as usize == k).count();
                                let line = |a: (f32, f32), b: (f32, f32)| {
                                    (0..12)
                                        .map(|t| {
                                            let t = t as f32 / 11.;
                                            (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
                                        })
                                        .collect::<Vec<_>>()
                                };
                                strokes[first] = line((x0, y0), (x1, y1));
                                // Exactly two strokes: drop the others, add one if needed.
                                for _ in 1..count {
                                    strokes.remove(first + 1);
                                    owner.remove(first + 1);
                                }
                                strokes.insert(first + 1, line((x1, y0), (x0, y1)));
                                owner.insert(first + 1, k as u32);
                            }
                            for (s, o) in strokes.iter_mut().zip(&owner) {
                                if *o as usize == k {
                                    s.iter_mut().for_each(|p| {
                                        *p = (cx + (p.0 - cx) * f, y1 + (p.1 - y1) * f)
                                    });
                                }
                            }
                        }
                        // Height of the target against the median digit height.
                        let height = |k: usize| {
                            let ys: Vec<f32> = strokes
                                .iter()
                                .zip(&owner)
                                .filter(|(_, o)| **o as usize == k)
                                .flat_map(|(s, _)| s.iter().map(|p| p.1))
                                .collect();
                            ys.iter().copied().fold(f32::MIN, f32::max)
                                - ys.iter().copied().fold(f32::MAX, f32::min)
                        };
                        let mut digits: Vec<f32> = labels
                            .iter()
                            .enumerate()
                            .filter(|(_, l)| l.chars().all(|c| c.is_ascii_digit()))
                            .map(|(k, _)| height(k))
                            .collect();
                        digits.sort_by(f32::total_cmp);
                        let ink = Ink {
                            strokes: strokes
                                .iter()
                                .map(|s| Stroke {
                                    points: s.iter().map(|&(x, y)| Point::new(x, y)).collect(),
                                })
                                .collect(),
                        };
                        let all: Vec<u32> = (0..ink.strokes.len() as u32).collect();
                        let (scale, _) = model.score_pairs(&ink, &all).unwrap();
                        for (k, label) in labels.iter().enumerate() {
                            if label != target {
                                continue;
                            }
                            let sym: Vec<u32> = (0..owner.len() as u32)
                                .filter(|&s| owner[s as usize] as usize == k)
                                .collect();
                            let p = model.score_symbol(&ink, &all, &sym, scale).unwrap();
                            let (own, other) = if target == "x" { (ix, iu) } else { (iu, ix) };
                            p_other += f64::from(p[other] / (p[own] + p[other]).max(1e-9));
                            if let Some(&d) = digits.get(digits.len() / 2) {
                                ratio += f64::from(height(k) / d);
                            }
                            letters += 1;
                        }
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
                        let best = r.candidates.first().map_or("", |c| c.latex.as_str());
                        lines += 1;
                        let expected = latex.split_whitespace().collect::<Vec<_>>().join(" ");
                        if best == expected {
                            exact += 1;
                        } else {
                            let other = if target == "x" { "X" } else { "x" };
                            let flipped: Vec<&str> = expected
                                .split(' ')
                                .map(|t| if t == target { other } else { t })
                                .collect();
                            if best == flipped.join(" ") {
                                swapped += 1;
                            }
                        }
                    }
                }
                println!(
                    "{name}\t{group}\t{f}\t{lines}\t{exact}\t{swapped}\t{:.3}\t{:.2}",
                    p_other / letters.max(1) as f64,
                    ratio / letters.max(1) as f64
                );
            }
        }
    }
}
