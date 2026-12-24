// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Profile to engine settings, on synthetic profiles only.
use inkcommons_graphometry::engine::{fit, joins, letters};
use serde_json::{json, Value};

fn ok(median: f64) -> Value {
    json!({ "status": "ok", "n": 20, "within": { "median": median } })
}

fn ellipse(n: usize, w: f64, h: f64) -> Vec<[f64; 2]> {
    (0..n)
        .map(|i| {
            let t = std::f64::consts::TAU * (0.1 + i as f64 / (n - 1) as f64);
            [w / 2. * (1. + t.cos()), h / 2. * (1. + t.sin())]
        })
        .collect()
}

fn shape(mean: Vec<[f64; 2]>) -> Value {
    let n = mean.len();
    let widen: Vec<[f64; 2]> = mean.iter().map(|p| [p[0] * 0.2, 0.]).collect();
    json!({ "status": "ok", "n": 12, "points": n, "parameterisation": "arc_length",
            "mean": mean, "modes": [{ "variance": 0.5, "vector": widen }] })
}

/// A synthetic profile: measures, an o with two allographs, a skipped x,
/// a join per pair and a class join.
fn profile() -> Value {
    json!({
        "format": "inkcommons-style-profile",
        "measures": {
            "word.slant": ok(12.0),
            "line.baseline_angle": ok(-1.5),
        },
        "letters": {
            "o": { "status": "ok", "class": "round", "allographs": {
                "c1": { "status": "ok", "frequency": 0.75, "assignment": "cluster",
                        "strokes": [{ "shape": shape(ellipse(16, 0.8, 1.0)) }] },
                "c2": { "status": "ok", "frequency": 0.25, "assignment": "cluster",
                        "strokes": [{ "shape": shape(ellipse(16, 1.2, 1.0)) }] },
                "c3": { "status": "low_n", "frequency": 0.05, "assignment": "cluster",
                        "strokes": [] },
            }},
            "x": { "status": "low_n", "class": "body" },
            "a": { "status": "ok", "class": "round", "allographs": {
                "c1": { "status": "ok", "frequency": 1.0, "assignment": "cluster",
                        "strokes": [{ "shape": { "status": "low_n", "n": 3 } }] },
            }},
            "w": { "status": "ok", "class": "body", "allographs": {
                "c1": { "status": "ok", "frequency": 1.0, "assignment": "cluster",
                        "strokes": [{ "shape": shape(vec![[0., 0.], [40., 1.]]) }] },
            }},
        },
        "joins": {
            "nu": { "status": "ok", "n": 30, "p_connect": ok(0.25),
                    "exit_height": ok(0.9), "entry_height": { "status": "low_n" } },
            "ma": { "status": "low_n", "n": 2, "p_connect": ok(0.0) },
            "round>body": { "status": "ok", "n": 40, "p_connect": ok(0.5) },
            "il": { "status": "ok", "n": 30, "p_connect": ok(1.0), "exit_height": ok(9.0) },
        },
    })
}

#[test]
fn letter_templates_keep_only_usable_allographs() {
    let l = letters(&profile());
    assert_eq!(l.keys().copied().collect::<Vec<_>>(), vec!['o']);
    let o = &l[&'o'];
    assert_eq!(o.len(), 2);
    assert_eq!(o[0].frequency, 0.75);
    assert_eq!(o[0].strokes[0].mean.len(), 16);
    assert_eq!(o[0].strokes[0].modes.len(), 1);
}

#[test]
fn joins_keep_letter_pairs_with_status_ok() {
    let j = joins(&profile());
    assert_eq!(
        j.keys().copied().collect::<Vec<_>>(),
        vec![('i', 'l'), ('n', 'u')]
    );
    let nu = &j[&('n', 'u')];
    assert_eq!(nu.p_connect, 0.25);
    assert_eq!(nu.exit_height, Some(0.9));
    assert_eq!(nu.entry_height, None);
    // Heights are clamped to the engine's range.
    assert_eq!(j[&('i', 'l')].exit_height, Some(3.0));
}

#[test]
fn the_fit_drives_the_engine_deterministically() {
    let f = fit(&profile());
    assert!((f.pen.slant - 12f64.to_radians().tan()).abs() < 1e-12);
    assert_eq!(f.style.global.baseline_angle, -1.5);
    assert_eq!(f.style.letters.len(), 1);
    assert_eq!(f.style.joins.len(), 2);
    assert!(f.style.valid());
    let a = f.write("bonjour à vous", 4).unwrap();
    assert_eq!(a, f.write("bonjour à vous", 4).unwrap());
    assert_ne!(a, f.write("bonjour à vous", 5).unwrap());
    assert!(a.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
    let names: Vec<&str> = f.fitted.iter().map(|(k, _)| *k).collect();
    assert!(names.contains(&"letter_templates") && names.contains(&"pair_joins"));
}

#[test]
fn an_empty_profile_keeps_the_hand() {
    let f = fit(&json!({}));
    assert!(f.style.letters.is_empty() && f.style.joins.is_empty());
    assert_eq!(f.style.global, Default::default());
}
