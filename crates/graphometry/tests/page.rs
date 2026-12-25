// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Page and line-scale measures on synthetic pages whose layout is known.
use inkcommons_cursive::{layout_school_with_options, CursiveOptions, FrenchHand, FrenchStyle};
use inkcommons_graphometry::engine::ink_of;
use inkcommons_graphometry::page::{measure_page, split_lines};
use inkcommons_graphometry::population::pool;
use inkcommons_graphometry::profile::{build, InputCounts, Options, Role, Sample, SampleMeta};
use inkcommons_graphometry::style::{measure_line, AlignedLine};
use inkcommons_recognizer::Ink;
use serde_json::Value;

/// Engine x-height at the test scale (body 0.42 engine units, scale 30).
const XH: f64 = 0.42 * 30.0;

/// The layout drawn onto a synthetic page, in x-heights.
#[derive(Clone, Copy)]
struct Truth {
    spacing: f64,
    margin: f64,
    margin_drift: f64,
    size_drift: f64,
    bow: f64,
    word_offset: f64,
    size_slope: f64,
}

const PLAIN: Truth = Truth {
    spacing: 4.0,
    margin: 0.0,
    margin_drift: 0.0,
    size_drift: 0.0,
    bow: 0.0,
    word_offset: 0.0,
    size_slope: 0.0,
};

const LINES: [&str; 5] = [
    "le chat boit du lait dans la cuisine",
    "une petite maison au bord de la mer",
    "il fait beau ce matin sur la colline",
    "nous lisons un livre dans le jardin",
    "la lune monte sur le vieux moulin",
];

/// A page of [LINES] in the school hand with `truth` applied, as one sample:
/// the ink, a character index per point into the whole text, and the text.
fn page(truth: Truth, seed: u64) -> (Ink, Vec<Vec<u32>>, String) {
    let features = FrenchHand::Traditionnelle.school_features().unwrap();
    let pen = CursiveOptions {
        variation: 0.0,
        ..features.pen()
    };
    let mut state = seed.wrapping_mul(2654435761).wrapping_add(17);
    let mut uniform = move || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    };
    let (mut ink, mut letters) = (Ink::default(), Vec::<Vec<u32>>::new());
    let mut offset = 0u32;
    for (k, text) in LINES.iter().enumerate() {
        let points = layout_school_with_options(
            text,
            seed * 10 + k as u64,
            &pen,
            &FrenchStyle::default(),
            &features,
        )
        .unwrap();
        let (mut line, line_letters) = ink_of(&points, 30.0);
        let chars: Vec<char> = text.chars().collect();
        // Word of every character, and one baseline offset per word.
        let mut word = 0usize;
        let words: Vec<usize> = chars
            .iter()
            .map(|c| {
                if *c == ' ' {
                    word += 1;
                }
                word
            })
            .collect();
        let shifts: Vec<f64> = (0..=word)
            .map(|_| uniform() * truth.word_offset * 3f64.sqrt())
            .collect();
        let xs: Vec<f64> = line
            .strokes
            .iter()
            .flat_map(|s| &s.points)
            .map(|p| f64::from(p.x))
            .collect();
        let (x0, x1) = xs.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |r, x| {
            (r.0.min(*x), r.1.max(*x))
        });
        let (mid, half) = ((x0 + x1) / 2.0, (x1 - x0) / 2.0);
        let scale = 1.0 + truth.size_drift * k as f64;
        for (s, l) in line.strokes.iter_mut().zip(&line_letters) {
            for (p, &c) in s.points.iter_mut().zip(l) {
                let (x, y) = (f64::from(p.x) - x0, f64::from(p.y));
                // Height grows along the line, about the baseline (y = 0).
                let y = y * (1.0 + truth.size_slope * x / XH);
                // The bow: the middle of the line lifted above its ends.
                let u = (f64::from(p.x) - mid) / half;
                let y = y - truth.bow * XH * (1.0 - u * u) + shifts[words[c as usize]] * XH;
                let (x, y) = (x * scale, y * scale);
                p.x = (x + (truth.margin + truth.margin_drift * k as f64) * XH) as f32;
                p.y = (y + truth.spacing * XH * k as f64) as f32;
            }
        }
        letters.extend(
            line_letters
                .into_iter()
                .map(|l| l.into_iter().map(|c| c + offset).collect()),
        );
        ink.strokes.extend(line.strokes);
        offset += chars.len() as u32 + 1;
    }
    (ink, letters, LINES.join("\n"))
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

#[test]
fn a_page_splits_into_its_lines() {
    let (ink, letters, text) = page(PLAIN, 1);
    let lines = split_lines(&ink, &letters, &text);
    assert_eq!(lines.len(), LINES.len());
    for ((_, l, t), want) in lines.iter().zip(LINES) {
        assert_eq!(t, want);
        let n = t.chars().count() as u32;
        assert!(l.iter().flatten().all(|&c| c < n));
    }
    // A text without a newline is one line.
    let one = split_lines(&ink, &letters, LINES[0]);
    assert_eq!(one.len(), 1);
}

#[test]
fn page_measures_recover_the_drawn_layout() {
    let truth = Truth {
        spacing: 3.5,
        margin: 1.0,
        margin_drift: 0.4,
        size_drift: 0.05,
        ..PLAIN
    };
    let (ink, letters, text) = page(truth, 2);
    let p = measure_page(&split_lines(&ink, &letters, &text)).unwrap();
    assert_eq!(p.lines.len(), LINES.len());
    // Lengths are in the page x-height: the median line's, 1 + 2 drift times
    // the first line's.
    let page_xh = 1.0 + 2.0 * truth.size_drift;
    let spacing = median(p.line_spacing.clone());
    eprintln!(
        "spacing {spacing:.3}, margin drift {:?}, size drift {:?}",
        p.margin_drift, p.size_drift
    );
    assert!(
        (spacing - truth.spacing / page_xh).abs() < 0.1,
        "spacing {spacing}"
    );
    let drift = p.margin_drift.unwrap();
    assert!(
        (drift - truth.margin_drift / page_xh).abs() < 0.05,
        "margin drift {drift}"
    );
    let size = p.size_drift.unwrap();
    assert!(
        (size - truth.size_drift / page_xh).abs() < 0.008,
        "size drift {size}"
    );
    // Margins grow down the page, from the first line.
    assert!(p.left_margin[0] < 0.2 && p.left_margin.windows(2).all(|w| w[1] > w[0]));
    assert_eq!(p.line_length.len(), LINES.len());
    assert!(p.right_edge.iter().any(|&r| r < 1e-9));
}

#[test]
fn line_measures_recover_bow_word_offsets_and_size_slope() {
    let plain = page(PLAIN, 3);
    let lines = split_lines(&plain.0, &plain.1, &plain.2);
    let measured = |lines: &[(Ink, Vec<Vec<u32>>, String)],
                    f: &dyn Fn(&inkcommons_graphometry::style::LineStyle) -> Option<f64>|
     -> f64 {
        median(
            lines
                .iter()
                .filter_map(|(ink, letters, text)| {
                    f(&measure_line(&AlignedLine { ink, letters, text }).unwrap())
                })
                .collect(),
        )
    };
    let base = (
        measured(&lines, &|s| s.baseline_bow),
        measured(&lines, &|s| s.word_offset_sd),
        measured(&lines, &|s| s.size_slope),
    );
    eprintln!(
        "plain: bow {:.3}, word offsets {:.3}, size slope {:.4}",
        base.0, base.1, base.2
    );
    assert!(
        base.0.abs() < 0.1 && base.1 < 0.08 && base.2.abs() < 0.005,
        "{base:?}"
    );
    for (truth, field) in [
        (Truth { bow: 0.5, ..PLAIN }, "bow"),
        (Truth { bow: -0.3, ..PLAIN }, "bow"),
        (
            Truth {
                word_offset: 0.25,
                ..PLAIN
            },
            "word offsets",
        ),
        (
            Truth {
                size_slope: 0.01,
                ..PLAIN
            },
            "size slope",
        ),
    ] {
        let drawn = page(truth, 3);
        let lines = split_lines(&drawn.0, &drawn.1, &drawn.2);
        let (got, want, tol) = match field {
            "bow" => (measured(&lines, &|s| s.baseline_bow), truth.bow, 0.1),
            "word offsets" => (
                measured(&lines, &|s| s.word_offset_sd),
                truth.word_offset,
                0.08,
            ),
            _ => (measured(&lines, &|s| s.size_slope), truth.size_slope, 0.003),
        };
        eprintln!("{field}: drawn {want}, measured {got:.4}");
        assert!((got - want).abs() < tol, "{field}: {got} for {want}");
    }
}

fn profile_of(truth: Truth, seeds: std::ops::Range<u64>) -> Value {
    let owned: Vec<_> = seeds.map(|seed| page(truth, seed)).collect();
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
    build(&samples, &InputCounts::default(), &Options::default())
}

fn central(v: &Value) -> f64 {
    v["within"]["median"]
        .as_f64()
        .or_else(|| v["within"]["mean"].as_f64())
        .unwrap_or_else(|| panic!("no centre: {v}"))
}

#[test]
fn the_profile_layout_holds_the_page_measures() {
    let truth = Truth {
        spacing: 4.5,
        margin_drift: -0.3,
        bow: 0.4,
        ..PLAIN
    };
    let p = profile_of(truth, 10..14);
    let layout = &p["layout"];
    assert_eq!(layout["line"]["spacing"]["status"], "ok", "{layout}");
    assert!(
        (central(&layout["line"]["spacing"]) - 4.5).abs() < 0.25,
        "{layout}"
    );
    assert!(
        (central(&layout["line"]["margin_drift"]) + 0.3).abs() < 0.1,
        "{layout}"
    );
    assert!(
        (central(&layout["line"]["baseline_bow"]) - 0.4).abs() < 0.15,
        "{layout}"
    );
    for key in ["left_margin", "length", "right_edge", "word_offset_sd"] {
        assert!(
            layout["line"][key]["n"].as_u64().unwrap() > 0,
            "{key}: {layout}"
        );
    }
    assert!(layout["size_drift"]["down_page"]["n"].as_u64().unwrap() > 0);
    // The page counts as its lines for the line measures.
    let slant = &p["measures"]["word.slant"];
    assert_eq!(
        slant["n"].as_u64().unwrap(),
        4 * LINES.len() as u64,
        "{slant}"
    );
}

#[test]
fn single_lines_leave_page_measures_unavailable() {
    let (ink, letters, text) = page(PLAIN, 5);
    let lines = split_lines(&ink, &letters, &text);
    let samples: Vec<Sample> = lines
        .iter()
        .map(|(ink, letters, text)| Sample {
            ink,
            text: Some(text),
            letters: Some(letters),
            role: Role::Training,
            meta: SampleMeta::default(),
        })
        .collect();
    let p = build(&samples, &InputCounts::default(), &Options::default());
    assert_eq!(p["layout"]["line"]["spacing"]["status"], "unavailable");
    assert_eq!(
        p["layout"]["line"]["spacing"]["reason"],
        "no_multiline_sample"
    );
    // The line-scale shape still comes from single lines.
    assert!(p["layout"]["line"]["baseline_bow"]["n"].as_u64().unwrap() > 0);
}

#[test]
fn populations_pool_the_layout_between_writers() {
    let profiles: Vec<Value> = (0..5)
        .map(|w| {
            let truth = Truth {
                spacing: 3.5 + 0.3 * w as f64,
                ..PLAIN
            };
            profile_of(truth, 20 + 3 * w..23 + 3 * w)
        })
        .collect();
    let refs: Vec<&Value> = profiles.iter().collect();
    let pooled = pool(&refs, "2026-12").unwrap();
    let spacing = &pooled.profile["layout"]["line"]["spacing"];
    assert_eq!(spacing["status"], "ok", "{spacing}");
    // Writers differ: the between-writer spread holds the 0.3 steps.
    let between = spacing["between"]["sd"].as_f64().unwrap();
    assert!(between > 0.2 && between < 0.8, "{spacing}");
    let four: Vec<&Value> = refs[..4].to_vec();
    let small = pool(&four, "2026-12").unwrap();
    assert_ne!(small.profile["layout"]["line"]["spacing"]["status"], "ok");
}
