// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Every `n_of` and `status` of a built profile is one the style profile
//! schema v1 lists, so a new measure cannot leave the schema behind.
//! Synthetic Cursive lines only.
use inkcommons_cursive::{layout_french_hand, FrenchHand, FrenchStyle};
use inkcommons_graphometry::engine::ink_of;
use inkcommons_graphometry::profile::{build, InputCounts, Options, Role, Sample, SampleMeta};
use serde_json::Value;
use std::collections::BTreeSet;

const LINES: [&str; 6] = [
    "le chat boit du lait",
    "une maison bleue",
    "il fait beau ce matin",
    "la plume et le cahier",
    "bonjour mon ami",
    "elle lit un livre",
];

fn schema_enum(schema: &Value, key: &str) -> BTreeSet<String> {
    schema["$defs"]["status"]["properties"][key]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect()
}

fn collect(v: &Value, key: &str, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(map) => {
            if let Some(Value::String(s)) = map.get(key) {
                out.insert(s.clone());
            }
            map.values().for_each(|c| collect(c, key, out));
        }
        Value::Array(items) => items.iter().for_each(|c| collect(c, key, out)),
        _ => {}
    }
}

#[test]
fn profile_units_are_in_the_schema() {
    let schema: Value =
        serde_json::from_str(include_str!("../../../schema/style-profile.v1.json")).unwrap();
    let hand = FrenchHand::Ecole;
    let lines: Vec<_> = LINES
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let points = layout_french_hand(
                text,
                100 + i as u64,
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
        .zip(LINES)
        .map(|((ink, letters), text)| Sample {
            ink,
            text: Some(text),
            letters: Some(letters),
            role: Role::Training,
            meta: SampleMeta::default(),
        })
        .collect();
    let profile = build(&samples, &InputCounts::default(), &Options::default());
    for key in ["n_of", "status"] {
        let allowed = schema_enum(&schema, key);
        let mut used = BTreeSet::new();
        collect(&profile, key, &mut used);
        assert!(!used.is_empty(), "no {key} in the profile");
        let unknown: Vec<_> = used.difference(&allowed).collect();
        assert!(
            unknown.is_empty(),
            "{key} values missing from the schema: {unknown:?}"
        );
    }
}
