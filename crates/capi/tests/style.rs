//! Style populations and synthesis from a profile through the C interface:
//! the replies equal direct calls of `crates/graphometry`, and the
//! safeguards hold (export from 5 writers only, individual profiles only).
//! Every writer is synthetic: seeded lines of the Cursive engine.
use inkcommons::*;
use inkcommons_cursive::{export_inkml, layout_french_hand, FrenchHand, FrenchStyle};
use inkcommons_graphometry::engine::{fit, ink_of};
use inkcommons_graphometry::population;
use inkcommons_graphometry::profile::{self, InputCounts, Options, Role, Sample, SampleMeta};
use serde_json::{json, Value};
use std::ptr::{null, null_mut};

type Call = unsafe extern "C" fn(
    *const InkcommonsEngine,
    *const u8,
    usize,
    *mut *mut u8,
    *mut usize,
) -> i32;

fn call(f: Call, request: &Value) -> (i32, Value) {
    let bytes = serde_json::to_vec(request).unwrap();
    let (mut ptr, mut len) = (null_mut(), 0usize);
    // SAFETY: valid request bytes and output pointers; engine may be null.
    let code = unsafe { f(null(), bytes.as_ptr(), bytes.len(), &mut ptr, &mut len) };
    // SAFETY: the library wrote a reply of this length.
    let reply = serde_json::from_slice(unsafe { std::slice::from_raw_parts(ptr, len) }).unwrap();
    // SAFETY: released once, unmodified.
    unsafe { inkcommons_reply_free(ptr, len) };
    (code, reply)
}

const TEXTS: [&str; 6] = [
    "le chat boit du lait",
    "une maison bleue",
    "il fait beau ce matin",
    "la plume et le cahier",
    "bonjour mon ami",
    "elle lit un livre",
];

/// The profile of a synthetic writer: one hand, one seed per line, with
/// the engine's own letter indices as the alignment.
fn writer(hand: FrenchHand, seed: u64) -> Value {
    let lines: Vec<_> = TEXTS
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let points = layout_french_hand(
                text,
                seed + i as u64,
                &hand.pen(),
                &FrenchStyle::default(),
                hand,
            )
            .unwrap();
            ink_of(&points, 40.0)
        })
        .collect();
    let samples: Vec<Sample<'_>> = lines
        .iter()
        .zip(TEXTS)
        .map(|((ink, letters), text)| Sample {
            ink,
            text: Some(text),
            letters: Some(letters),
            role: Role::Training,
            meta: SampleMeta::default(),
        })
        .collect();
    let opts = Options {
        created: "2026-12".into(),
        ..Options::default()
    };
    profile::build(&samples, &InputCounts::default(), &opts)
}

fn writers(n: usize) -> Vec<Value> {
    FrenchHand::ALL
        .iter()
        .take(n)
        .enumerate()
        .map(|(i, &h)| writer(h, 100 * (i as u64 + 1)))
        .collect()
}

#[test]
fn populations_equal_direct_pooling() {
    let profiles = writers(6);
    let (set, other) = profiles.split_at(5);
    let refs: Vec<&Value> = set.iter().collect();
    let pooled = population::pool(&refs, "2026-12").unwrap();
    let request =
        json!({"version": 1, "profiles": set, "created": "2026-12", "compare": [other[0], set[0]]});
    let (code, reply) = call(inkcommons_style_population, &request);
    assert_eq!(code, OK, "{reply}");
    assert_eq!(reply["population"], pooled.profile);
    assert_eq!(reply["writers"], json!(pooled.writers));
    assert_eq!(reply["export"], population::export(&pooled).unwrap());
    assert_eq!(
        reply["comparisons"],
        json!([
            population::compare(&pooled, &other[0]),
            population::compare(&pooled, &set[0])
        ])
    );
    assert_eq!(reply["population"]["privacy"]["publishable"], true);
    let z = &reply["comparisons"][0];
    assert!(z.as_object().unwrap().values().any(|v| v["z"].is_number()));
}

#[test]
fn small_sets_are_never_exported() {
    let profiles = writers(4);
    let request = json!({"version": 1, "profiles": profiles, "created": "2026-12"});
    let (code, reply) = call(inkcommons_style_population, &request);
    assert_eq!(code, OK, "{reply}");
    assert_eq!(reply["export"], Value::Null);
    assert_eq!(reply["population"]["privacy"]["publishable"], false);
    assert_eq!(reply["comparisons"], json!([]));
}

#[test]
fn population_refusals() {
    let profiles = writers(5);
    let (_, pooled) = call(
        inkcommons_style_population,
        &json!({"version": 1, "profiles": profiles, "created": "2026-12"}),
    );
    let mut mixed = profiles.clone();
    mixed[0] = pooled["population"].clone();
    for (request, status) in [
        (
            json!({"version": 1, "profiles": [], "created": "2026-12"}),
            INVALID_REQUEST,
        ),
        (
            json!({"version": 1, "profiles": mixed, "created": "2026-12"}),
            INVALID_REQUEST,
        ),
        (
            json!({"version": 1, "profiles": profiles, "created": "2026-13"}),
            INVALID_REQUEST,
        ),
        (
            json!({"version": 1, "profiles": profiles, "created": "2026-12", "x": 1}),
            INVALID_REQUEST,
        ),
        (
            json!({"version": 2, "profiles": profiles, "created": "2026-12"}),
            UNSUPPORTED_VERSION,
        ),
    ] {
        let (code, reply) = call(inkcommons_style_population, &request);
        assert_eq!(code, status, "{reply}");
        assert!(reply["error"].is_string());
    }
}

#[test]
fn synthesis_from_a_profile_equals_the_fitted_engine() {
    let profile = writer(FrenchHand::Traditionnelle, 7);
    let points = fit(&profile).write("bonjour", 3).unwrap();
    let expected = export_inkml("bonjour", &points, PROFILE_HAND, 3, "fr").unwrap();
    let request = json!({"version": 1, "text": "bonjour", "profile": profile, "seed": 3});
    let (code, reply) = call(inkcommons_synthesize, &request);
    assert_eq!(code, OK, "{reply}");
    assert_eq!(reply["inkml"], expected);
    // Long texts are wrapped as with a hand.
    let long = json!({"version": 1, "text": TEXTS.join(" "), "profile": profile, "seed": 3, "lineWidth": 30});
    let (code, reply) = call(inkcommons_synthesize, &long);
    assert_eq!(code, OK, "{reply}");
    assert!(reply["lines"].as_array().unwrap().len() > 1);
    // Exactly one of hand and profile, and only a style profile.
    for request in [
        json!({"version": 1, "text": "a", "seed": 1}),
        json!({"version": 1, "text": "a", "seed": 1, "hand": "ecole", "profile": profile}),
        json!({"version": 1, "text": "a", "seed": 1, "profile": {"format": "other"}}),
    ] {
        let (code, reply) = call(inkcommons_synthesize, &request);
        assert_eq!(code, INVALID_REQUEST, "{reply}");
    }
}
