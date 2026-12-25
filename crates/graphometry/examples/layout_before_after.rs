// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Multi-scale layout before and after `layout::write_page`, on synthetic
//! writers only.
//!
//! Each writer draws a layout (line spacing, margin drift, size drift, bow,
//! word offsets, size change along the line), writes six school-hand pages
//! with it and gets a profile. A new page is then written from the profile
//! two ways: "before", as the preview stacked lines until now (the profile's
//! line spacing, flat lines), and "after", with `LayoutStyle::from_profile`.
//! Both pages are measured again and compared with the writer's layout.
//!
//! ```text
//! cargo run --release -p inkcommons-graphometry --example layout_before_after -- [WRITERS]
//! ```
use inkcommons_cursive::{layout_school_with_options, CursiveOptions, FrenchHand, FrenchStyle};
use inkcommons_graphometry::engine::ink_of;
use inkcommons_graphometry::layout::{write_page, LayoutStyle};
use inkcommons_graphometry::page::{measure_page, split_lines, PageLine};
use inkcommons_graphometry::profile::{build, InputCounts, Options, Role, Sample, SampleMeta};
use inkcommons_graphometry::style::LineStyle;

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
        variation: 0.0,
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

/// Uniform in [lo, hi] from a seeded LCG.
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

const KEYS: [&str; 6] = [
    "line_spacing",
    "margin_drift",
    "size_down_page",
    "baseline_bow",
    "word_offset_sd",
    "size_along_line",
];

fn values(s: &LayoutStyle) -> [f64; 6] {
    [
        s.line_spacing,
        s.margin_drift,
        s.size_down_page,
        s.baseline_bow,
        s.word_offset_sd,
        s.size_along_line,
    ]
}

/// The layout measured on one written page.
fn remeasure(style: &LayoutStyle, seed: u64) -> [f64; 6] {
    let (ink, letters, text) = write_page(&lines(seed), style, seed);
    let page = measure_page(&split_lines(&ink, &letters, &text)).unwrap();
    let line =
        |f: &dyn Fn(&LineStyle) -> Option<f64>| median(page.lines.iter().filter_map(f).collect());
    [
        median(page.line_spacing.clone()),
        page.margin_drift.unwrap_or(0.0),
        page.size_drift.unwrap_or(0.0),
        line(&|s| s.baseline_bow),
        line(&|s| s.word_offset_sd),
        line(&|s| s.size_slope),
    ]
}

fn main() {
    let writers: u64 = std::env::args().nth(1).map_or(8, |a| a.parse().unwrap());
    let mut before = [0.0f64; 6];
    let mut after = [0.0f64; 6];
    for w in 0..writers {
        let mut d = Draw(w + 1);
        let truth = LayoutStyle {
            line_spacing: d.in_range(3.0, 5.5),
            margin_drift: d.in_range(-0.5, 0.5),
            size_down_page: d.in_range(-0.04, 0.04),
            baseline_bow: d.in_range(-0.4, 0.4),
            word_offset_sd: d.in_range(0.0, 0.2),
            size_along_line: d.in_range(-0.008, 0.008),
            ..LayoutStyle::default()
        };
        let owned: Vec<_> = (0..6)
            .map(|k| {
                let seed = 100 * (w + 1) + k;
                write_page(&lines(seed), &truth, seed)
            })
            .collect();
        let samples: Vec<Sample> = owned
            .iter()
            .map(|(ink, letters, text)| Sample {
                ink,
                text: Some(text),
                letters: Some(letters),
                role: Role::Training,
                meta: SampleMeta::default(),
            })
            .collect();
        let profile = build(&samples, &InputCounts::default(), &Options::default());
        let fitted = LayoutStyle::from_profile(&profile);
        let stacked = LayoutStyle {
            line_spacing: fitted.line_spacing,
            ..LayoutStyle::default()
        };
        let want = values(&truth);
        let seed = 9000 + w;
        for (sum, got) in [
            (&mut before, remeasure(&stacked, seed)),
            (&mut after, remeasure(&fitted, seed)),
        ] {
            for k in 0..6 {
                sum[k] += (got[k] - want[k]).abs() / writers as f64;
            }
        }
    }
    println!("mean absolute error over {writers} synthetic writers (x-heights; size per line or per x-height)");
    println!("{:<18} {:>10} {:>10}", "measure", "before", "after");
    for k in 0..6 {
        println!("{:<18} {:>10.4} {:>10.4}", KEYS[k], before[k], after[k]);
    }
}
