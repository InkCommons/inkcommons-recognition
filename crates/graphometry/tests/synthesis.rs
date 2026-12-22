// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

use inkcommons_graphometry::empirical::{fit, synthesize, AxisAssumption, Example, FitError};
use inkcommons_recognizer::{Ink, Point, Stroke};

fn rectangle(aspect: f32) -> Ink {
    Ink {
        strokes: vec![Stroke {
            points: vec![Point::new(0., 0.), Point::new(aspect, 1.)],
        }],
    }
}

#[test]
fn fit_and_generate_are_seeded_and_roundtrip_synthetic_metadata() {
    let a = rectangle(3.0);
    let b = rectangle(4.0);
    let examples = [
        Example {
            transcript: "bonjour",
            ink: &a,
        },
        Example {
            transcript: "bonjour",
            ink: &b,
        },
    ];
    let profile = fit(&examples, AxisAssumption::SameUnitAndScale).unwrap();
    let first = synthesize(&profile, 11).unwrap();
    let again = synthesize(&profile, 11).unwrap();
    assert_eq!(first, again);
    assert!([3.0, 4.0].contains(&first.target_aspect));
    let doc = inkcommons_inkml::read(&first.inkml).unwrap();
    assert_eq!(doc.annotation("truth"), Some("bonjour"));
    assert_eq!(
        doc.annotation("inkcommons-graphometry-origin"),
        Some("synthetic")
    );
    let metadata: serde_json::Value =
        serde_json::from_str(doc.annotation("inkcommons-graphometry-generation").unwrap()).unwrap();
    assert_eq!(metadata["method"], "empirical_word_aspect_v1");
    assert_eq!(metadata["seed"], "11");
    assert_eq!(
        metadata["cursive_revision"],
        "d594bb49aa94a91e0290432362c2fd064c145ea8"
    );
    assert!(include_str!("../../../Cargo.toml")
        .contains(metadata["cursive_revision"].as_str().unwrap()));
    assert_eq!(metadata["timing"], "synthetic");
    assert_eq!(metadata["pressure"], "synthetic");
    let mut minx = f32::INFINITY;
    let mut maxx = f32::NEG_INFINITY;
    let mut miny = f32::INFINITY;
    let mut maxy = f32::NEG_INFINITY;
    for p in doc.ink.strokes.iter().flat_map(|s| &s.points) {
        minx = minx.min(p.x);
        maxx = maxx.max(p.x);
        miny = miny.min(p.y);
        maxy = maxy.max(p.y);
    }
    let aspect = f64::from(maxx - minx) / f64::from(maxy - miny);
    assert!((aspect - first.target_aspect).abs() < 0.001);
}

#[test]
fn reject_mixed_transcripts_and_degenerate_ink() {
    let a = rectangle(3.0);
    let b = rectangle(4.0);
    let mixed = [
        Example {
            transcript: "a",
            ink: &a,
        },
        Example {
            transcript: "b",
            ink: &b,
        },
    ];
    assert_eq!(
        fit(&mixed, AxisAssumption::SameUnitAndScale).unwrap_err(),
        FitError::MixedTranscripts
    );
    let blank = Ink::default();
    assert_eq!(
        fit(
            &[Example {
                transcript: "a",
                ink: &blank
            }],
            AxisAssumption::SameUnitAndScale
        )
        .unwrap_err(),
        FitError::DegenerateInk
    );
}

#[test]
fn extreme_scales_are_rejected_and_input_is_unchanged() {
    let input = rectangle(0.0001);
    let snapshot = input.clone();
    let profile = fit(
        &[Example {
            transcript: "bonjour",
            ink: &input,
        }],
        AxisAssumption::SameUnitAndScale,
    )
    .unwrap();
    assert_eq!(
        synthesize(&profile, 42).unwrap_err(),
        inkcommons_graphometry::empirical::SynthesisError::ExcessiveScale
    );
    assert_eq!(input, snapshot);
}

#[test]
fn sampling_explores_the_empirical_choices_reproducibly() {
    let a = rectangle(3.0);
    let b = rectangle(4.0);
    let profile = fit(
        &[
            Example {
                transcript: "bonjour",
                ink: &a,
            },
            Example {
                transcript: "bonjour",
                ink: &b,
            },
        ],
        AxisAssumption::SameUnitAndScale,
    )
    .unwrap();
    let choices: Vec<_> = (0..16)
        .map(|seed| synthesize(&profile, seed).unwrap().target_aspect)
        .collect();
    assert!(choices.contains(&3.0));
    assert!(choices.contains(&4.0));
}
