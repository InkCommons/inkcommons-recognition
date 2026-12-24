// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Style profiles built from synthetic Cursive lines only.
use inkcommons_cursive::{layout_school_with_options, CursiveOptions, FrenchHand, FrenchStyle};
use inkcommons_graphometry::profile::{build, InputCounts, Options, Role, Sample, SampleMeta};
use inkcommons_recognizer::{Ink, Point, Stroke};
use serde_json::Value;

const LINES: [&str; 6] = [
    "le chat boit du lait dans la cuisine",
    "une petite maison au bord de la mer",
    "il fait beau ce matin sur la colline",
    "nous lisons un livre dans le jardin",
    "the quick brown fox jumps over a dog",
    "mon ami dessine un bateau sur la plage",
];

fn line(text: &str, seed: u64, slant: f64, times: bool) -> (Ink, Vec<Vec<u32>>) {
    let pen = CursiveOptions {
        slant,
        variation: 0.3,
        ..CursiveOptions::default()
    };
    let features = FrenchHand::Traditionnelle.school_features().unwrap();
    let points =
        layout_school_with_options(text, seed, &pen, &FrenchStyle::default(), &features).unwrap();
    let (mut ink, mut letters) = (Ink::default(), Vec::<Vec<u32>>::new());
    for p in points {
        if p.pen_down == 0 || ink.strokes.is_empty() {
            ink.strokes.push(Stroke { points: Vec::new() });
            letters.push(Vec::new());
        }
        ink.strokes.last_mut().unwrap().points.push(Point {
            x: p.x as f32,
            y: p.y as f32,
            t: times.then_some(p.time_ms as f32),
            pressure: None,
        });
        letters.last_mut().unwrap().push(p.letter);
    }
    (ink, letters)
}

fn corpus(slant: f64, times: bool) -> Vec<(String, Ink, Vec<Vec<u32>>)> {
    (0..24)
        .map(|i| {
            let text = LINES[i % LINES.len()];
            let (ink, letters) = line(text, 100 + i as u64, slant, times);
            (text.to_string(), ink, letters)
        })
        .collect()
}

fn profile(lines: &[(String, Ink, Vec<Vec<u32>>)], aligned: bool) -> Value {
    let samples: Vec<Sample> = lines
        .iter()
        .map(|(text, ink, letters)| Sample {
            ink,
            text: aligned.then_some(text.as_str()),
            letters: aligned.then_some(letters.as_slice()),
            role: Role::Training,
            meta: SampleMeta {
                language: Some("fr".into()),
                input_method: Some("stylus".into()),
                ..SampleMeta::default()
            },
        })
        .collect();
    let counts = InputCounts {
        files: 3,
        ..InputCounts::default()
    };
    build(
        &samples,
        &counts,
        &Options {
            bootstrap: 50,
            created: "2026-12".into(),
            ..Options::default()
        },
    )
}

#[test]
fn slant_is_recovered_in_degrees() {
    for slant in [0.0, 0.3] {
        let p = profile(&corpus(slant, true), true);
        let m = &p["measures"]["word.slant"];
        assert_eq!(m["status"], "ok");
        let deg = m["within"]["median"].as_f64().unwrap();
        let expected = f64::atan(slant).to_degrees();
        assert!((deg - expected).abs() < 2.0, "{slant}: {deg} vs {expected}");
        let ci = m["estimate"]["mean_ci95"].as_array().unwrap();
        assert!(ci[0].as_f64().unwrap() <= ci[1].as_f64().unwrap());
    }
}

#[test]
fn frequent_letters_get_shapes_and_joins() {
    let p = profile(&corpus(0.2, true), true);
    let a = &p["letters"]["a"];
    assert_eq!(a["status"], "ok");
    let c1 = &a["allographs"]["c1"];
    let shape = &c1["strokes"][0]["shape"];
    assert_eq!(shape["status"], "ok");
    assert_eq!(shape["mean"].as_array().unwrap().len(), 32);
    assert!(shape["modes"].as_array().is_some_and(|m| !m.is_empty()));
    let h = c1["geometry"]["height"]["within"]["mean"].as_f64().unwrap();
    assert!((0.7..1.4).contains(&h), "a height {h} x-heights");
    // A letter seen once falls back to its class.
    assert_eq!(p["letters"]["k"]["status"], "low_n");
    assert_eq!(p["letters"]["k"]["fallback"]["from"], "class:ascender");
    let le = &p["joins"]["le"];
    assert_eq!(le["status"], "ok");
    assert!(le["p_connect"]["within"]["mean"].as_f64().unwrap() > 0.5);
    assert!(p["joins"]["body>round"]["n"].as_u64().unwrap() > 0);
    assert!(p["marks"]["i_dot"]["n"].as_u64().unwrap() >= 5);
    assert_eq!(p["kinematics"]["pauses"]["between_words"]["status"], "ok");
}

#[test]
fn profile_holds_no_text_and_is_personal() {
    let p = profile(&corpus(0.2, true), true);
    let s = serde_json::to_string(&p).unwrap();
    for text in LINES {
        assert!(!s.contains(text));
        for word in text.split(' ').filter(|w| w.len() >= 4) {
            assert!(!s.contains(&format!("\"{word}\"")), "{word} leaked");
        }
    }
    assert_eq!(p["privacy"]["publishable"], false);
    assert_eq!(p["scope"], "individual");
    assert_eq!(p["created"], "2026-12");
    assert_eq!(p["input"]["samples"], 24);
    assert_eq!(p["input"]["languages"]["fr"], 24);
}

#[test]
fn without_alignment_letter_measures_are_unavailable() {
    let p = profile(&corpus(0.2, false), false);
    assert_eq!(p["input"]["text_aligned"], false);
    assert_eq!(p["input"]["channels"]["time"], false);
    assert_eq!(p["measures"]["word.slant"]["status"], "ok");
    assert_eq!(
        p["measures"]["letter.ascender_ratio"]["status"],
        "unavailable"
    );
    assert_eq!(
        p["measures"]["letter.ascender_ratio"]["reason"],
        "no_text_alignment"
    );
    assert_eq!(
        p["measures"]["kinematics.speed"]["reason"],
        "no_time_channel"
    );
    assert_eq!(p["letters"], serde_json::json!({}));
}

#[test]
fn same_seed_same_profile() {
    let lines = corpus(0.2, true);
    assert_eq!(profile(&lines, true), profile(&lines, true));
}

/// Set `STYLE_PROFILE_DUMP=DIR` to write the synthetic profiles for schema validation.
#[test]
fn dump_for_schema_validation() {
    let Ok(dir) = std::env::var("STYLE_PROFILE_DUMP") else {
        return;
    };
    for (name, aligned, times) in [("aligned", true, true), ("plain", false, false)] {
        let p = profile(&corpus(0.2, times), aligned);
        std::fs::write(
            format!("{dir}/{name}.json"),
            serde_json::to_string_pretty(&p).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn report_renders_offline_in_both_languages() {
    use inkcommons_graphometry::report::{render, Lang};
    let p = profile(&corpus(0.2, true), true);
    for (lang, word) in [
        (Lang::En, "Letter shapes"),
        (Lang::Fr, "Formes des lettres"),
    ] {
        let html = render(&p, lang);
        assert!(html.contains(word));
        assert!(html.contains("<polyline"));
        assert!(!html.contains("<script") && !html.contains("http"));
        for text in LINES {
            assert!(!html.contains(text));
        }
    }
    let plain = render(&profile(&corpus(0.2, false), false), Lang::Fr);
    assert!(plain.contains("Pas d’alignement"));
}
