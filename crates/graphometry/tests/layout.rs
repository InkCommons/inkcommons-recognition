// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Page layout round trips on synthetic engine lines only: a layout written
//! as a page and measured again, at the line and the page scale.
use inkcommons_cursive::{layout_school_with_options, CursiveOptions, FrenchHand, FrenchStyle};
use inkcommons_graphometry::engine::ink_of;
use inkcommons_graphometry::layout::{write_page, LayoutStyle, DEFAULT_LINE_SPACING, KEYS};
use inkcommons_graphometry::page::{measure_page, split_lines, PageLine};
use inkcommons_graphometry::population::pool;
use inkcommons_graphometry::profile::{build, InputCounts, Options, Role, Sample, SampleMeta};
use inkcommons_graphometry::style::{measure_line, AlignedLine, LineStyle};
use serde_json::Value;

const LINES: [&str; 5] = [
    "le chat boit du lait dans la cuisine",
    "une petite maison au bord de la mer",
    "il fait beau ce matin sur la colline",
    "nous lisons un livre dans le jardin",
    "la lune monte sur le vieux moulin",
];

/// School-hand lines, one engine seed each, flat and at one size.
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

/// Everything measured on a written page, as one layout.
fn remeasure(style: &LayoutStyle, seed: u64) -> LayoutStyle {
    let (ink, letters, text) = write_page(&lines(seed), style, seed);
    let page = measure_page(&split_lines(&ink, &letters, &text)).unwrap();
    assert_eq!(page.lines.len(), LINES.len());
    let line =
        |f: &dyn Fn(&LineStyle) -> Option<f64>| median(page.lines.iter().filter_map(f).collect());
    LayoutStyle {
        line_spacing: median(page.line_spacing.clone()),
        margin_drift: page.margin_drift.unwrap(),
        baseline_bow: line(&|s| s.baseline_bow),
        word_offset_sd: line(&|s| s.word_offset_sd),
        size_along_line: line(&|s| s.size_slope),
        size_down_page: page.size_drift.unwrap(),
        line_length: Some(median(page.line_length.clone())),
        ..LayoutStyle::default()
    }
}

fn close(name: &str, got: f64, want: f64, tol: f64) {
    assert!((got - want).abs() <= tol, "{name}: {got:.4} for {want:.4}");
}

/// Tolerances of the round trip, by scale.
fn check(got: &LayoutStyle, want: &LayoutStyle) {
    eprintln!("drawn {want:?}\nmeasured {got:?}");
    close("line_spacing", got.line_spacing, want.line_spacing, 0.1);
    close("margin_drift", got.margin_drift, want.margin_drift, 0.06);
    close(
        "size_down_page",
        got.size_down_page,
        want.size_down_page,
        0.008,
    );
    close("baseline_bow", got.baseline_bow, want.baseline_bow, 0.1);
    close(
        "word_offset_sd",
        got.word_offset_sd,
        want.word_offset_sd,
        0.08,
    );
    close(
        "size_along_line",
        got.size_along_line,
        want.size_along_line,
        0.003,
    );
}

#[test]
fn the_neutral_layout_is_the_flat_ruled_page() {
    let neutral = LayoutStyle::default();
    assert_eq!(neutral.defaults.len(), KEYS.len());
    assert_eq!(neutral.line_spacing, DEFAULT_LINE_SPACING);
    let got = remeasure(&neutral, 1);
    check(&got, &neutral);
}

#[test]
fn a_layout_comes_back_at_every_scale() {
    for (seed, style) in [
        (
            2,
            LayoutStyle {
                line_spacing: 3.2,
                margin_drift: 0.4,
                size_down_page: 0.04,
                baseline_bow: 0.4,
                size_along_line: 0.008,
                ..LayoutStyle::default()
            },
        ),
        (
            3,
            LayoutStyle {
                line_spacing: 5.0,
                margin_drift: -0.3,
                size_down_page: -0.03,
                baseline_bow: -0.3,
                word_offset_sd: 0.2,
                ..LayoutStyle::default()
            },
        ),
    ] {
        check(&remeasure(&style, seed), &style);
    }
}

#[test]
fn a_page_keeps_every_point_and_index() {
    let source = lines(4);
    let style = LayoutStyle {
        line_spacing_sd: 0.3,
        margin_sd: 0.5,
        word_offset_sd: 0.1,
        ..LayoutStyle::default()
    };
    let (ink, letters, text) = write_page(&source, &style, 4);
    assert_eq!(text, LINES.join("\n"));
    let points: usize = source
        .iter()
        .flat_map(|l| &l.0.strokes)
        .map(|s| s.points.len())
        .sum();
    assert_eq!(
        ink.strokes.iter().map(|s| s.points.len()).sum::<usize>(),
        points
    );
    for (s, l) in ink.strokes.iter().zip(&letters) {
        assert_eq!(s.points.len(), l.len());
    }
    let back = split_lines(&ink, &letters, &text);
    for ((_, l, t), (_, want, w)) in back.iter().zip(&source) {
        assert_eq!(t, w);
        assert_eq!(l, want);
    }
    // Same seed, same page.
    assert_eq!(write_page(&source, &style, 4).0, ink);
}

fn profile_of(style: &LayoutStyle, seeds: std::ops::Range<u64>) -> Value {
    let owned: Vec<_> = seeds
        .map(|seed| write_page(&lines(seed), style, seed))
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
    build(&samples, &InputCounts::default(), &Options::default())
}

#[test]
fn profile_to_page_and_back() {
    let writer = LayoutStyle {
        line_spacing: 3.6,
        margin_drift: 0.25,
        baseline_bow: 0.3,
        size_along_line: -0.006,
        size_down_page: 0.03,
        ..LayoutStyle::default()
    };
    let profile = profile_of(&writer, 10..16);
    let fitted = LayoutStyle::from_profile(&profile);
    // Every key the profile measured is no longer a default.
    for key in [
        "line_spacing",
        "margin_drift",
        "baseline_bow",
        "size_along_line",
        "size_down_page",
    ] {
        assert!(!fitted.is_default(key), "{key}: {fitted:?}");
    }
    check(&fitted, &writer);
    // A new page with the fitted layout measures as the writer's.
    check(&remeasure(&fitted, 20), &writer);
}

#[test]
fn single_lines_leave_the_page_keys_default() {
    let (ink, letters, text) = write_page(&lines(5), &LayoutStyle::default(), 5);
    let parts = split_lines(&ink, &letters, &text);
    let samples: Vec<Sample> = parts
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
    let style = LayoutStyle::from_profile(&p);
    for key in [
        "line_spacing",
        "margin_drift",
        "margin_sd",
        "size_down_page",
        "line_length",
    ] {
        assert!(style.is_default(key), "{key}: {style:?}");
    }
    assert_eq!(style.line_spacing, DEFAULT_LINE_SPACING);
    // The line scale still comes from the lines.
    assert!(!style.is_default("baseline_bow"));
    // A profile without any layout is all defaults.
    let none = LayoutStyle::from_profile(&serde_json::json!({}));
    assert_eq!(none, LayoutStyle::default());
    // Single lines measured flat stay flat.
    let flat = &measure_line(&AlignedLine {
        ink: &parts[0].0,
        letters: &parts[0].1,
        text: &parts[0].2,
    })
    .unwrap();
    assert!(flat.baseline_bow.unwrap().abs() < 0.1);
}

#[test]
fn pages_drawn_from_a_population_vary_like_its_writers() {
    let profiles: Vec<Value> = (0..5)
        .map(|w| {
            let style = LayoutStyle {
                line_spacing: 3.0 + 0.5 * w as f64,
                ..LayoutStyle::default()
            };
            profile_of(&style, 30 + 3 * w..33 + 3 * w)
        })
        .collect();
    let refs: Vec<&Value> = profiles.iter().collect();
    let population = pool(&refs, "2026-12").unwrap().profile;
    let between = &population["layout"]["line"]["spacing"]["between"];
    let (m, sd) = (
        between["mean"].as_f64().unwrap(),
        between["sd"].as_f64().unwrap(),
    );
    let drawn: Vec<f64> = (0..400)
        .map(|seed| LayoutStyle::draw(&population, seed).line_spacing)
        .collect();
    let mean = drawn.iter().sum::<f64>() / drawn.len() as f64;
    let spread =
        (drawn.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / drawn.len() as f64).sqrt();
    eprintln!("population {m:.3} ± {sd:.3}, drawn {mean:.3} ± {spread:.3}");
    close("mean", mean, m, 0.1);
    close("spread", spread, sd, 0.15);
    assert!(spread > 0.4, "pages must not all take the mean writer");
    let one = LayoutStyle::draw(&population, 7);
    assert!(!one.is_default("line_spacing"));
    // Measured by no writer: default.
    assert!(one.is_default("line_length") || one.line_length.is_some());
    // A population of four writers has nothing `ok` to draw from.
    let four = pool(&refs[..4], "2026-12").unwrap().profile;
    assert!(LayoutStyle::draw(&four, 7).is_default("line_spacing"));
}
