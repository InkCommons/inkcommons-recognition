// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Line-scale layout over engine lines that carry their own baseline
//! jitter, on synthetic writers only.
//!
//! Each writer asks for a word baseline spread, a bow and a size change
//! along the line, drawn near flat (as real writers often are). Pages are
//! written with `layout::write_page` over engine lines with jitter and
//! measured again; the mean absolute error against the writer is printed.
//!
//! ```text
//! cargo run --release -p inkcommons-graphometry --example layout_jitter -- [WRITERS]
//! ```
use inkcommons_cursive::{layout_school_with_options, CursiveOptions, FrenchHand, FrenchStyle};
use inkcommons_graphometry::engine::ink_of;
use inkcommons_graphometry::layout::{write_page, LayoutStyle};
use inkcommons_graphometry::page::{split_lines, PageLine};
use inkcommons_graphometry::style::{measure_line, AlignedLine, LineStyle};

const LINES: [&str; 5] = [
    "le chat boit du lait dans la cuisine",
    "une petite maison au bord de la mer",
    "il fait beau ce matin sur la colline",
    "nous lisons un livre dans le jardin",
    "la lune monte sur le vieux moulin",
];

fn lines(seed: u64) -> Vec<PageLine> {
    let features = FrenchHand::Traditionnelle.school_features().unwrap();
    let pen = CursiveOptions {
        variation: 1.0,
        ..features.pen()
    };
    LINES
        .iter()
        .enumerate()
        .map(|(k, text)| {
            let points = layout_school_with_options(
                text,
                seed * 10 + k as u64,
                &pen,
                &FrenchStyle::default(),
                &features,
            )
            .unwrap();
            let (ink, letters) = ink_of(&points, 30.0);
            (ink, letters, text.to_string())
        })
        .collect()
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

struct Draw(u64);
impl Draw {
    fn in_range(&mut self, lo: f64, hi: f64) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        lo + (hi - lo) * ((self.0 >> 11) as f64 / (1u64 << 53) as f64)
    }
}

fn main() {
    let writers: u64 = std::env::args().nth(1).map_or(8, |a| a.parse().unwrap());
    let mut err = [0.0f64; 3];
    let mut over = 0usize;
    for w in 0..writers {
        let mut d = Draw(w + 1);
        let writer = LayoutStyle {
            word_offset_sd: d.in_range(0.0, 0.06),
            baseline_bow: d.in_range(-0.03, 0.03),
            size_along_line: d.in_range(-0.002, 0.002),
            defaults: Vec::new(),
            ..LayoutStyle::default()
        };
        let mut all: Vec<LineStyle> = Vec::new();
        for k in 0..4 {
            let seed = 500 * (w + 1) + k;
            let (ink, letters, text) = write_page(&lines(seed), &writer, seed);
            for (ink, letters, text) in split_lines(&ink, &letters, &text) {
                all.push(
                    measure_line(&AlignedLine {
                        ink: &ink,
                        letters: &letters,
                        text: &text,
                    })
                    .unwrap(),
                );
            }
        }
        let m = |f: fn(&LineStyle) -> Option<f64>| median(all.iter().filter_map(f).collect());
        let got = [
            m(|l| l.word_offset_sd),
            m(|l| l.baseline_bow),
            m(|l| l.size_slope),
        ];
        let want = [
            writer.word_offset_sd,
            writer.baseline_bow,
            writer.size_along_line,
        ];
        if got[0] > want[0] + 0.01 {
            over += 1;
        }
        for k in 0..3 {
            err[k] += (got[k] - want[k]).abs() / writers as f64;
        }
    }
    println!("{writers} near-flat synthetic writers over engine lines with jitter");
    println!("word_offset_sd |err| {:.4}", err[0]);
    println!("baseline_bow   |err| {:.4}", err[1]);
    println!("size_along     |err| {:.5}", err[2]);
    println!("writers overshot by more than 0.01 in word offsets: {over}");
}
