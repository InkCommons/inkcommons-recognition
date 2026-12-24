// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Fidelity of the style preview on synthetic writers whose truth is known.
//!
//! Each writer is an engine hand with its own pen and, for some, writer
//! letter forms (a print capital M in four strokes, an exclamation mark with
//! a detached dot) and pen lifts between some letters. Their training lines
//! give a style profile, with the engine's own letter indices as alignment.
//! The profile is fitted twice: global parameters only (the first preview)
//! and with every part (letter templates, joins per pair, letter spacing).
//! Both fits then write held-out texts, compared with the writer's own ink of
//! the same texts: mean DTW distance per letter in x-heights, and line
//! measures.
//!
//! ```sh
//! cargo run --release -p inkcommons-graphometry --example style_fidelity
//! ```
//!
//! No real ink is read. The report goes to standard output. With
//! `FIDELITY_SVG=DIR`, one SVG per writer shows its own ink of the first
//! held-out text above both fits.
use std::collections::BTreeMap;

use inkcommons_cursive::{
    layout_french_styled, Allograph, CursiveOptions, FrenchHand, FrenchStyle, JoinStyle,
    MarkSchedule, PenPoint, ShapeModel, StyleProfile, Writer,
};
use inkcommons_graphometry::engine::{fit_with, ink_of, Fitted, Parts};
use inkcommons_graphometry::fidelity::{compare, Fidelity};
use inkcommons_graphometry::profile::{build, InputCounts, Options, Role, Sample, SampleMeta};
use inkcommons_graphometry::style::AlignedLine;

/// Training lines: every lowercase letter several times, capitals M and B,
/// exclamation marks.
const TRAIN: [&str; 12] = [
    "Merci beaucoup pour le bureau !",
    "Ma mère achète du pain et du beurre",
    "Bonjour, le chat dort sur la chaise",
    "Mon ami a vu un oiseau bleu ce matin !",
    "Mardi nous irons au marché couvert",
    "Bravo pour ce beau travail !",
    "le quartier du port est calme le soir",
    "Merci, la journée était vraiment parfaite",
    "Mon frère joue au tennis avec Zoé",
    "Bientôt les vacances au bord de la mer !",
    "Max a pris un kayak sur le lac gelé",
    "Mes voisins gardent wapitis et yacks",
];
const TRAIN_SEEDS: [u64; 3] = [3, 17, 29];
const HELD_OUT: [&str; 4] = [
    "Merci beaucoup !",
    "Ma mère arrive demain matin",
    "Bonne journée à vous !",
    "le bureau ouvre bientôt",
];
const HELD_OUT_SEEDS: [u64; 2] = [101, 202];

struct Truth {
    name: &'static str,
    hand: FrenchHand,
    pen: CursiveOptions,
    style: StyleProfile,
}

fn line(points: &[(f64, f64)]) -> ShapeModel {
    ShapeModel {
        mean: points.to_vec(),
        modes: Vec::new(),
    }
}

fn own(strokes: &[&[(f64, f64)]]) -> Vec<Allograph> {
    vec![Allograph {
        frequency: 1.0,
        strokes: strokes.iter().map(|s| line(s)).collect(),
        own_structure: true,
    }]
}

fn writers() -> Vec<Truth> {
    let print_m = own(&[
        &[(0.0, 0.0), (0.0, 1.3), (0.02, 2.6)],
        &[(0.02, 2.6), (0.3, 1.8), (0.55, 1.0)],
        &[(0.55, 1.0), (0.8, 1.8), (1.08, 2.6)],
        &[(1.08, 2.6), (1.1, 1.3), (1.1, 0.0)],
    ]);
    let bang = own(&[
        &[(0.1, 2.5), (0.08, 1.6), (0.06, 0.6)],
        &[(0.05, 0.08), (0.06, 0.0)],
    ]);
    let mut compact = StyleProfile::default();
    compact.letters.insert('M', print_m.clone());
    compact.letters.insert('!', bang.clone());
    compact.global.ascender = 1.3;
    compact.global.letter_spacing = -0.08;
    for (a, b) in [('e', 'r'), ('o', 'u'), ('r', 'c'), ('a', 'u')] {
        compact.joins.insert(
            (a, b),
            JoinStyle {
                p_connect: 0.0,
                exit_height: None,
                entry_height: None,
                curve: None,
            },
        );
    }
    let mut print = StyleProfile::default();
    print.letters.insert('M', print_m);
    print.letters.insert('!', bang);
    vec![
        Truth {
            name: "compact everyday hand, print M, lifts",
            hand: FrenchHand::Everyday,
            pen: CursiveOptions {
                width: 0.8,
                slant: 0.12,
                word_spacing: 0.32,
                variation: 0.3,
                ..FrenchHand::Everyday.pen()
            },
            style: compact,
        },
        Truth {
            name: "manuscript hand, print M",
            hand: FrenchHand::Manuscript,
            pen: CursiveOptions {
                variation: 0.3,
                ..FrenchHand::Manuscript.pen()
            },
            style: print,
        },
        Truth {
            name: "anglaise, no own forms",
            hand: FrenchHand::Anglaise,
            pen: CursiveOptions {
                variation: 0.3,
                ..FrenchHand::Anglaise.pen()
            },
            style: StyleProfile::default(),
        },
    ]
}

fn truth_ink(t: &Truth, text: &str, seed: u64) -> Vec<PenPoint> {
    layout_french_styled(
        text,
        seed,
        &t.pen,
        &FrenchStyle::default(),
        t.hand,
        &Writer::default(),
        MarkSchedule::default(),
        &t.style,
    )
    .expect("truth writer")
    .points
}

fn fidelity(real: &[PenPoint], generated: &[PenPoint], text: &str) -> Option<Fidelity> {
    let (ri, rl) = ink_of(real, 30.0);
    let (gi, gl) = ink_of(generated, 30.0);
    compare(
        &AlignedLine {
            ink: &ri,
            letters: &rl,
            text,
        },
        &AlignedLine {
            ink: &gi,
            letters: &gl,
            text,
        },
    )
    .ok()
}

/// Mean DTW and mean absolute measure differences over the held-out texts.
fn score(t: &Truth, f: &Fitted) -> (f64, BTreeMap<&'static str, f64>, usize) {
    let (mut dtw, mut n, mut deltas) = (0.0, 0, BTreeMap::<&str, (f64, usize)>::new());
    let mut failed = 0;
    for text in HELD_OUT {
        for seed in HELD_OUT_SEEDS {
            let Ok(generated) = f.write(text, seed) else {
                failed += 1;
                continue;
            };
            let Some(fid) = fidelity(&truth_ink(t, text, seed), &generated, text) else {
                failed += 1;
                continue;
            };
            if let Some(d) = fid.dtw {
                dtw += d;
                n += 1;
            }
            for m in &fid.measures {
                if let Some(d) = m.difference() {
                    let e = deltas.entry(m.name).or_default();
                    e.0 += d.abs();
                    e.1 += 1;
                }
            }
        }
    }
    let deltas = deltas
        .into_iter()
        .map(|(k, (s, c))| (k, s / c as f64))
        .collect();
    (dtw / n.max(1) as f64, deltas, failed)
}

fn svg(rows: &[(&str, Vec<PenPoint>)]) -> String {
    let mut out = String::from("<svg xmlns='http://www.w3.org/2000/svg' width='1400' height='");
    out += &format!("{}'>", rows.len() * 160);
    for (r, (label, pts)) in rows.iter().enumerate() {
        let oy = 120.0 + r as f64 * 160.0;
        out += &format!(
            "<text x='5' y='{}' font-size='12'>{label}</text>",
            oy - 95.0
        );
        let mut d = String::new();
        for p in pts {
            let (x, y) = (20.0 + p.x * 60.0, oy + p.y * 60.0);
            d += &format!("{}{x:.1},{y:.1} ", if p.pen_down == 0 { "M" } else { "L" });
        }
        out += &format!("<path d='{d}' fill='none' stroke='black' stroke-width='1.2'/>");
    }
    out + "</svg>"
}

fn main() {
    println!("| writer | fit | mean DTW per letter (x-heights) | |Δ slant| (°) | |Δ letter width| | |Δ word gap| | |Δ ascender ratio| | |Δ connection rate| | failed |");
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    for t in writers() {
        let mut owned = Vec::new();
        for text in TRAIN {
            for seed in TRAIN_SEEDS {
                let (ink, letters) = ink_of(&truth_ink(&t, text, seed), 30.0);
                owned.push((text, ink, letters));
            }
        }
        let samples: Vec<Sample> = owned
            .iter()
            .map(|(text, ink, letters)| Sample {
                ink,
                text: Some(text),
                letters: Some(letters),
                role: Role::Training,
                meta: SampleMeta::default(),
            })
            .collect();
        let profile = build(&samples, &InputCounts::default(), &Options::default());
        let mut rows = vec![("truth", truth_ink(&t, HELD_OUT[0], 101))];
        for (label, parts) in [("global only", Parts::GLOBAL), ("full style", Parts::ALL)] {
            let f = fit_with(&profile, parts);
            rows.push((label, f.write(HELD_OUT[0], 101).unwrap_or_default()));
            let (dtw, d, failed) = score(&t, &f);
            let g = |k| d.get(k).map_or("–".to_string(), |v| format!("{v:.3}"));
            println!(
                "| {} | {label} | {dtw:.3} | {} | {} | {} | {} | {} | {failed} |",
                t.name,
                g("slant_deg"),
                g("letter_width"),
                g("word_gap"),
                g("ascender_ratio"),
                g("connection_rate"),
            );
        }
        if let Some(dir) = std::env::var_os("FIDELITY_SVG") {
            let path = std::path::Path::new(&dir).join(format!("{}.svg", t.name.len()));
            std::fs::write(path, svg(&rows)).unwrap();
        }
    }
}
