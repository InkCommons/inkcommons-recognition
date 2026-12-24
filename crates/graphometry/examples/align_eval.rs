// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Accuracy of the text-to-ink alignment on synthetic ink only.
//!
//! Writes isolated words and short lines with the pinned Cursive engine (three
//! school hands, random pen parameters, optional capture degradations), aligns
//! the known text with a CTC line model and compares the character index of
//! every point with the engine's. One TSV row per sample, then aggregates on
//! standard error.
//!
//! ```sh
//! cargo run --release -p inkcommons-graphometry --example align_eval -- MODEL_DIR OUT.tsv [N] [SEED] [--capture]
//! ```
//!
//! `MODEL_DIR` holds `model.safetensors` and `model.alphabet.txt`. No real ink
//! is read.
use inkcommons_cursive::{layout_school_with_options, CursiveOptions, FrenchHand, FrenchStyle};
use inkcommons_graphometry::align::{align, point_accuracy, stroke_gaps, Method, Thresholds};
use inkcommons_recognizer::{CtcRecognizer, Ink, Point, Stroke};
use std::fmt::Write as _;

const WORDS: &[&str] = &[
    "le", "la", "les", "un", "une", "chat", "chien", "maison", "jardin", "école", "été", "hiver",
    "lune", "soleil", "rivière", "forêt", "pomme", "poire", "lettre", "cahier", "crayon",
    "bonjour", "merci", "voilà", "très", "déjà", "fenêtre", "garçon", "leçon", "plage", "bateau",
    "oiseau", "nuage", "village", "montagne", "chemin", "table", "livre", "the", "cat", "house",
    "garden", "letter", "river", "window", "morning", "yellow", "quick", "brown", "jumps", "lazy",
    "dog", "hello", "little", "happy", "school", "write", "between", "simple", "number", "zéro",
    "quatre", "douze", "vingt", "jeudi", "kilo",
];

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + self.unit() * (hi - lo)
    }
    fn normal(&mut self) -> f64 {
        let (u, v) = (self.unit().max(1e-12), self.unit());
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }
}

/// Engine points to ink, with an optional rotation and jitter (in engine units).
fn ink_of(
    points: &[inkcommons_cursive::PenPoint],
    size: f64,
    rotation: f64,
    jitter: f64,
    rng: &mut Rng,
) -> (Ink, Vec<Vec<u32>>) {
    let (s, k) = rotation.sin_cos();
    let (mut ink, mut letters) = (Ink::default(), Vec::<Vec<u32>>::new());
    for p in points {
        if p.pen_down == 0 || ink.strokes.is_empty() {
            ink.strokes.push(Stroke { points: Vec::new() });
            letters.push(Vec::new());
        }
        let (x, y) = (p.x + rng.normal() * jitter, p.y + rng.normal() * jitter);
        ink.strokes.last_mut().unwrap().points.push(Point {
            x: ((k * x - s * y) * size) as f32,
            y: ((s * x + k * y) * size) as f32,
            t: Some(p.time_ms as f32),
            pressure: None,
        });
        letters.last_mut().unwrap().push(p.letter);
    }
    (ink, letters)
}

fn main() {
    let all: Vec<String> = std::env::args().collect();
    let capture = all.iter().any(|a| a == "--capture");
    let args: Vec<&String> = all
        .iter()
        .skip(1)
        .filter(|a| !a.starts_with("--"))
        .collect();
    let [model_dir, out, rest @ ..] = args.as_slice() else {
        eprintln!("usage: align_eval MODEL_DIR OUT.tsv [N] [SEED] [--capture]");
        std::process::exit(2);
    };
    let n: usize = rest.first().map_or(400, |s| s.parse().expect("N"));
    let seed: u64 = rest.get(1).map_or(1, |s| s.parse().expect("SEED"));
    let read = |f: &str| std::fs::read(format!("{model_dir}/{f}")).expect("model file");
    let model = CtcRecognizer::from_bytes(&read("model.safetensors"), &read("model.alphabet.txt"))
        .expect("model");
    let hands = [
        FrenchHand::Traditionnelle,
        FrenchHand::Ecole,
        FrenchHand::Eduscol2013A,
    ];
    let mut rng = Rng(seed);
    let mut rows =
        String::from("sample\tkind\thand\tchars\tctc\tframe_margin\tweakest\tctc_accuracy\tgaps\tgaps_accuracy\n");
    // (accuracy, margin, weakest) of every CTC alignment, for the threshold table.
    let mut ctc: Vec<(f64, f32, f32, bool)> = Vec::new();
    let (mut failed, mut gaps_ok, mut gaps_acc) = (0usize, 0usize, Vec::new());
    let mut controls: Vec<(f32, f32)> = Vec::new();
    let mut typos: Vec<(f32, f32)> = Vec::new();
    for i in 0..n {
        let line = i % 2 == 1;
        let words = if line {
            2 + (rng.next() % 3) as usize
        } else {
            1
        };
        let text: Vec<&str> = (0..words)
            .map(|_| WORDS[(rng.next() % WORDS.len() as u64) as usize])
            .collect();
        let text = text.join(" ");
        let hand = hands[(rng.next() % 3) as usize];
        let features = hand.school_features().expect("school hand");
        let pen = CursiveOptions {
            slant: rng.range(-0.1, 0.45),
            width: rng.range(0.75, 1.35),
            word_spacing: rng.range(0.3, 1.1),
            speed: rng.range(0.6, 1.8),
            variation: rng.range(0.0, 1.4),
            ..features.pen()
        };
        let Ok(points) =
            layout_school_with_options(&text, rng.next(), &pen, &FrenchStyle::default(), &features)
        else {
            continue;
        };
        let (rotation, jitter) = if capture {
            (rng.range(-3.0, 3.0).to_radians(), rng.range(0.0, 0.02))
        } else {
            (0.0, 0.0)
        };
        let size = rng.range(0.6, 1.8) * 40.0;
        let (ink, truth) = ink_of(&points, size, rotation, jitter, &mut rng);
        // Every CTC alignment, before thresholds, for calibration.
        let loose = Thresholds {
            frame_margin: f32::NEG_INFINITY,
            character: f32::NEG_INFINITY,
        };
        let (mut c_ok, mut margin, mut weakest, mut c_acc) = (false, f32::NAN, f32::NAN, f64::NAN);
        match align(&model, &ink, &text, loose) {
            Ok(a) if a.method == Method::Ctc => {
                c_ok = true;
                margin = a.frame_margin.unwrap();
                weakest = a.weakest.unwrap();
                c_acc = point_accuracy(&a.letters, &truth).unwrap_or(0.0);
                ctc.push((c_acc, margin, weakest, line));
            }
            _ => failed += 1,
        }
        // Control: a different text of the same kind, which thresholds must reject.
        let wrong: Vec<&str> = (0..words)
            .map(|_| WORDS[(rng.next() % WORDS.len() as u64) as usize])
            .collect();
        let wrong = wrong.join(" ");
        if wrong != text {
            if let Ok(a) = align(&model, &ink, &wrong, loose) {
                if a.method == Method::Ctc {
                    controls.push((a.frame_margin.unwrap(), a.weakest.unwrap()));
                }
            }
        }
        // Harder control: one letter replaced by another.
        let chars: Vec<char> = text.chars().collect();
        let spots: Vec<usize> = (0..chars.len())
            .filter(|&j| chars[j].is_alphabetic())
            .collect();
        let j = spots[(rng.next() % spots.len() as u64) as usize];
        let pool: Vec<char> = "abcdefghilmnoprstuvé"
            .chars()
            .filter(|c| *c != chars[j])
            .collect();
        let mut typo = chars.clone();
        typo[j] = pool[(rng.next() % pool.len() as u64) as usize];
        let typo: String = typo.into_iter().collect();
        if let Ok(a) = align(&model, &ink, &typo, loose) {
            if a.method == Method::Ctc {
                typos.push((a.frame_margin.unwrap(), a.weakest.unwrap()));
            }
        }
        let g = stroke_gaps(&ink, &text);
        let g_acc = g
            .as_ref()
            .and_then(|l| point_accuracy(l, &truth))
            .unwrap_or(f64::NAN);
        if g.is_some() {
            gaps_ok += 1;
            gaps_acc.push(g_acc);
        }
        writeln!(
            rows,
            "{i}\t{}\t{hand:?}\t{}\t{c_ok}\t{margin}\t{weakest}\t{c_acc}\t{}\t{g_acc}",
            if line { "line" } else { "word" },
            text.chars().count(),
            g.is_some()
        )
        .unwrap();
    }
    std::fs::write(out, rows).expect("write TSV");
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    let total = ctc.len() + failed;
    eprintln!(
        "{total} samples ({}), CTC aligned {} ({failed} failed), stroke-gap applicable {gaps_ok} (accuracy {:.3})",
        if capture { "capture degradations" } else { "clean" },
        ctc.len(),
        mean(&gaps_acc)
    );
    for kind in [false, true] {
        let a: Vec<f64> = ctc.iter().filter(|c| c.3 == kind).map(|c| c.0).collect();
        eprintln!(
            "  {}: all CTC alignments, mean point accuracy {:.3} (n = {})",
            if kind { "lines" } else { "words" },
            mean(&a),
            a.len()
        );
    }
    eprintln!("  margin  weakest  kept  mean_accuracy  kept_below_0.8  wrong_text_accepted  one_letter_wrong_accepted");
    for margin in [f32::NEG_INFINITY, -0.3, -0.15, -0.1, -0.07, -0.05] {
        for weakest in [f32::NEG_INFINITY, 0.02, 0.05, 0.1, 0.2] {
            let kept: Vec<f64> = ctc
                .iter()
                .filter(|c| c.1 >= margin && c.2 >= weakest)
                .map(|c| c.0)
                .collect();
            let bad = kept.iter().filter(|a| **a < 0.8).count();
            let wrong = controls
                .iter()
                .filter(|c| c.0 >= margin && c.1 >= weakest)
                .count();
            let typo = typos
                .iter()
                .filter(|c| c.0 >= margin && c.1 >= weakest)
                .count();
            eprintln!(
                "  {margin:>6}  {weakest:>7}  {:.3}  {:.3}  {bad}  {:.3}  {:.3}",
                kept.len() as f64 / total.max(1) as f64,
                mean(&kept),
                wrong as f64 / controls.len().max(1) as f64,
                typo as f64 / typos.len().max(1) as f64
            );
        }
    }
}
