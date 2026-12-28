//! Profile v2 (ADR 0040 point 3): group-level `truth`, `language`,
//! `direction` and `source`. See docs/spec/inkml-profile.md.
#![cfg(feature = "profile")]

use inkcommons_inkml::profile::{self, Direction, Profile, GROUP_TYPES};
use inkcommons_inkml::read;
use std::path::Path;

const GROUPS: &str = include_str!("../../../schema/examples/inkml-profile.v2/valid/groups.inkml");
const MINIMAL: &str = include_str!("../../../schema/examples/inkml-profile.v2/valid/minimal.inkml");

fn fixtures(kind: &str) -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../schema/examples/inkml-profile.v2")
        .join(kind);
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "inkml"))
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(p).unwrap())
        })
        .collect();
    files.sort();
    files
}

/// The same document without any `traceGroup` element: its traces in the
/// same order, directly under `ink`.
fn ungrouped(xml: &str) -> String {
    let (mut out, mut rest) = (String::new(), xml);
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let tag = &rest[..=rest.find('>').unwrap()];
        let group_annotation = tag.starts_with("<annotation") && out.contains("<trace");
        if tag.starts_with("<traceGroup") || tag.starts_with("</traceGroup") {
            rest = &rest[tag.len()..];
        } else if group_annotation && !tag.ends_with("/>") {
            let end = "</annotation>";
            rest = &rest[rest.find(end).unwrap() + end.len()..];
        } else if group_annotation {
            rest = &rest[tag.len()..];
        } else {
            out.push_str(tag);
            rest = &rest[tag.len()..];
        }
    }
    out.push_str(rest);
    out
}

/// Effective (truth, language, direction, source) of one stroke.
fn values(p: &Profile, stroke: u32) -> [Option<String>; 4] {
    [
        p.truth_of(stroke).map(String::from),
        p.language_of(stroke).map(String::from),
        p.direction_of(stroke).map(|d| d.as_str().into()),
        p.source_of(stroke).map(String::from),
    ]
}

fn some(values: [&str; 4]) -> [Option<String>; 4] {
    values.map(|v| Some(v.into()))
}

#[test]
fn spec_example_is_the_valid_fixture() {
    let spec = include_str!("../../../docs/spec/inkml-profile.md");
    let block = spec
        .split("```xml\n")
        .skip(1)
        .map(|b| b.split_once("```").unwrap().0)
        .find(|b| b.contains("\"version\": 2"))
        .unwrap();
    assert_eq!(block, GROUPS);
}

#[test]
fn groups_replace_document_values_for_their_traces_only() {
    let (doc, p) = profile::read(GROUPS).unwrap();
    assert_eq!(p.version, profile::GROUP_VERSION);
    // The group "hi" has no override and is not listed.
    let listed: Vec<_> = p
        .groups
        .iter()
        .map(|g| (g.id.as_deref().unwrap(), g.strokes.clone()))
        .collect();
    assert_eq!(listed, [("salam", 2..4), ("welcome", 4..6), ("ko", 4..5)]);
    let document = ["hi سلام ようこそ", "und", "ltr", "synthetic example"];
    let salam = ["سلام", "fa", "rtl", "synthetic example"];
    let welcome = [
        "ようこそ",
        "ja-Hira",
        "vertical-rl",
        "synthetic example, second hand",
    ];
    let ko = ["こ", welcome[1], welcome[2], welcome[3]];
    for (stroke, expected) in [document, document, salam, salam, ko, welcome]
        .into_iter()
        .enumerate()
    {
        assert_eq!(values(&p, stroke as u32), some(expected), "stroke {stroke}");
    }
    // Document values are unchanged; truth spans index the document truth
    // in logical order, although the Persian ink runs right to left.
    assert_eq!(p.truth.as_deref(), Some(document[0]));
    assert_eq!(p.direction, Some(Direction::Ltr));
    assert_eq!(p.truth_spans[1].chars, 3..7);
    assert_eq!(
        p.truth_spans[1]
            .ink
            .iter()
            .map(|r| r.stroke)
            .collect::<Vec<_>>(),
        [2, 3]
    );
    assert!(doc.ink.strokes[2].points[0].x > doc.ink.strokes[3].points[1].x);
    // Mixed directions: no single direction for the sample.
    assert_eq!(p.sample_direction(doc.ink.strokes.len()), None);
}

#[test]
fn groups_do_not_change_stroke_ordinals() {
    for (name, xml) in fixtures("valid") {
        let (doc, _) = profile::read(&xml).unwrap();
        let flat = ungrouped(&xml);
        assert_eq!(doc.ink, read(&flat).unwrap().ink, "{name}");
        assert_eq!(doc, read(&xml).unwrap(), "{name}");
    }
    assert_ne!(ungrouped(GROUPS), GROUPS);
}

#[test]
fn minimal_v2_profile_without_groups() {
    let (doc, p) = profile::read(MINIMAL).unwrap();
    assert_eq!(p.version, 2);
    assert!(p.groups.is_empty());
    assert_eq!(p.truth_of(0), Some("."));
    assert_eq!(p.direction_of(0), None);
    assert_eq!(p.sample_direction(doc.ink.strokes.len()), None);
}

/// A v2 sample with all four document values, one trace, then `groups`.
fn sample(groups: &str) -> String {
    format!(
        r#"<ink xmlns="http://www.w3.org/2003/InkML">
  <annotation type="truth">abc</annotation>
  <annotation type="language">en</annotation>
  <annotation type="direction">ltr</annotation>
  <annotation type="source">document</annotation>
  <annotation type="inkcommons-profile" encoding="application/json">{{"version":2,"traceIds":[],"truthSpans":[],"recognition":null}}</annotation>
  <trace>0 0</trace>
{groups}</ink>
"#
    )
}

fn annotation(kind: &str, value: &str) -> String {
    format!(r#"<annotation type="{kind}">{value}</annotation>"#)
}

/// A value of this annotation type and a label, valid for that type.
fn value(kind: &str, label: &str) -> String {
    match (kind, label) {
        ("language", "outer") => "fa".into(),
        ("language", _) => "ja-Hira".into(),
        ("direction", "outer") => "rtl".into(),
        ("direction", _) => "vertical-lr".into(),
        _ => label.into(),
    }
}

#[test]
fn each_annotation_overrides_in_a_nested_group() {
    let document = ["abc", "en", "ltr", "document"];
    let outer = GROUP_TYPES.map(|k| value(k, "outer"));
    for (i, kind) in GROUP_TYPES.into_iter().enumerate() {
        // Outer group with all four, an unannotated group, then an inner
        // group with one override.
        let all: String = GROUP_TYPES
            .iter()
            .map(|k| annotation(k, &value(k, "outer")))
            .collect();
        let inner = annotation(kind, &value(kind, "inner"));
        let groups = format!(
            "<traceGroup>{all}<trace>1 0</trace><traceGroup><traceGroup>{inner}<trace>2 0</trace></traceGroup></traceGroup><trace>3 0</trace></traceGroup><trace>4 0</trace>\n"
        );
        let xml = sample(&groups);
        let (doc, p) = profile::read(&xml).unwrap();
        assert_eq!(doc.ink.strokes.len(), 5);
        assert_eq!(p.groups.len(), 2);
        assert_eq!(
            (p.groups[0].strokes.clone(), p.groups[1].strokes.clone()),
            (1..4, 2..3)
        );
        let mut nested = outer.clone();
        nested[i] = value(kind, "inner");
        assert_eq!(values(&p, 0), some(document), "{kind}");
        assert_eq!(values(&p, 1), some(outer.each_ref().map(String::as_str)));
        assert_eq!(values(&p, 2), some(nested.each_ref().map(String::as_str)));
        assert_eq!(values(&p, 3), values(&p, 1));
        assert_eq!(values(&p, 4), some(document));
        assert_eq!(p.truth.as_deref(), Some("abc"));
        // Ordinals follow document order across group boundaries.
        let flat = ungrouped(&xml);
        assert!(!flat.contains("traceGroup") && flat.matches("<annotation").count() == 5);
        assert_eq!(doc.ink, read(&flat).unwrap().ink);
        for (ordinal, stroke) in doc.ink.strokes.iter().enumerate() {
            assert_eq!(stroke.points[0].x, ordinal as f32);
        }
    }
}

#[test]
fn groups_without_overrides_inherit_document_values() {
    // Other annotation types, even known document types, stay outside the
    // profile inside a group.
    let groups = format!(
        "<traceGroup xml:id=\"g\">{}{}{}<trace>1 0</trace></traceGroup>\n",
        annotation("hand", "other"),
        annotation("seed", "not a seed"),
        annotation("custom", "x"),
    );
    let (_, p) = profile::read(&sample(&groups)).unwrap();
    assert!(p.groups.is_empty());
    assert_eq!(values(&p, 1), values(&p, 0));
    assert_eq!(p.sample_direction(2), Some(Direction::Ltr));
    let empty = sample("<traceGroup/>\n");
    assert!(profile::read(&empty).unwrap().1.groups.is_empty());
}

#[test]
fn uniform_group_direction_is_the_sample_direction() {
    let groups = format!(
        "<traceGroup>{}<trace>1 0</trace></traceGroup>\n",
        annotation("direction", "rtl")
    );
    let (_, p) = profile::read(&sample(&groups)).unwrap();
    assert_eq!(p.sample_direction(2), None); // ltr then rtl
    let all = sample(&groups).replacen("<trace>0 0</trace>\n", "", 1);
    let (doc, p) = profile::read(&all).unwrap();
    assert_eq!(doc.ink.strokes.len(), 1);
    assert_eq!(p.sample_direction(1), Some(Direction::Rtl));
    assert_eq!(p.direction, Some(Direction::Ltr));
}

#[test]
fn invalid_fixtures_are_refused_and_their_v1_twins_read_as_before() {
    let invalid = fixtures("invalid");
    assert_eq!(invalid.len(), 6);
    for (name, xml) in invalid {
        assert!(read(&xml).is_ok(), "{name}");
        assert!(profile::read(&xml).is_err(), "{name}");
        assert!(profile::update(&xml, |_| {}).is_err(), "{name}");
        if name == "unsupported-version.inkml" {
            continue;
        }
        // In v1, the same group annotations are outside the profile.
        let v1 = xml.replacen(r#""version":2"#, r#""version":1"#, 1);
        assert_ne!(v1, xml);
        let (_, p) = profile::read(&v1).unwrap();
        assert_eq!((p.version, p.groups.len()), (1, 0), "{name}");
        assert_eq!(values(&p, 1), values(&p, 0));
        assert_eq!(profile::update(&v1, |_| {}).unwrap(), v1);
        // An explicit upgrade checks them.
        assert!(profile::update(&v1, |p| p.version = 2).is_err(), "{name}");
    }
}

#[test]
fn conflicting_or_invalid_group_values_are_refused() {
    let mut bad = Vec::new();
    for kind in GROUP_TYPES {
        let a = annotation(kind, &value(kind, "outer"));
        let b = annotation(kind, &value(kind, "inner"));
        bad.push(format!("<traceGroup>{a}{a}<trace>1 0</trace></traceGroup>"));
        bad.push(format!("<traceGroup>{a}{b}<trace>1 0</trace></traceGroup>"));
        // Annotations without traces describe no ink.
        bad.push(format!("<traceGroup>{a}</traceGroup>"));
        bad.push(format!(
            "<traceGroup>{a}<traceGroup/><traceGroup><annotation type=\"x\"/></traceGroup></traceGroup>"
        ));
    }
    for token in ["", " rtl", "RTL", "ttb", "vertical"] {
        bad.push(format!(
            "<traceGroup>{}<trace>1 0</trace></traceGroup>",
            annotation("direction", token)
        ));
    }
    for tag in ["", "fr_FR", "en-", "not a tag"] {
        bad.push(format!(
            "<traceGroup>{}<trace>1 0</trace></traceGroup>",
            annotation("language", tag)
        ));
    }
    // Annotation text only, as at document level.
    bad.push(
        "<traceGroup><annotation type=\"truth\">a<b/></annotation><trace>1 0</trace></traceGroup>"
            .into(),
    );
    for groups in bad {
        let xml = sample(&format!("{groups}\n"));
        assert!(read(&xml).is_ok(), "{groups}");
        assert!(profile::read(&xml).is_err(), "{groups}");
        assert!(profile::update(&xml, |_| {}).is_err(), "{groups}");
    }
}

#[test]
fn update_keeps_the_version_and_the_group_annotations() {
    let same = profile::update(GROUPS, |_| {}).unwrap();
    let (_, before) = profile::read(GROUPS).unwrap();
    assert_eq!(profile::read(&same).unwrap().1, before);
    assert!(same.contains(r#""version":2"#));
    // Group annotations are left byte for byte.
    let tail = |xml: &str| xml.split_once("<traceGroup").unwrap().1.to_owned();
    assert_eq!(tail(&same), tail(GROUPS));
    let relabelled = profile::update(GROUPS, |p| p.source = Some("other".into())).unwrap();
    let (_, after) = profile::read(&relabelled).unwrap();
    assert_eq!(after.groups, before.groups);
    assert_eq!(after.source_of(0), Some("other"));
    assert_eq!(after.source_of(5), Some("synthetic example, second hand"));
    assert_eq!(tail(&relabelled), tail(GROUPS));
    // Read only groups, no silent downgrade, no unknown version.
    assert!(profile::update(GROUPS, |p| p.groups[0].direction = None).is_err());
    assert!(profile::update(GROUPS, |p| p.groups.clear()).is_err());
    assert!(profile::update(GROUPS, |p| p.version = 1).is_err());
    assert!(profile::update(GROUPS, |p| p.version = 3).is_err());
    assert!(profile::update(MINIMAL, |p| p.version = 1).is_ok());
}

#[test]
fn new_profiles_are_v1_and_upgrade_only_on_request() {
    // Shaped like a replayed demo file: one group per greeting, no profile.
    let plain = format!(
        "<ink xmlns=\"http://www.w3.org/2003/InkML\"><traceGroup xml:id=\"greeting-1\">{}{}{}{}<trace>0 0</trace><trace>1 1</trace></traceGroup><traceGroup xml:id=\"greeting-2\">{}{}{}{}<trace>9 0</trace></traceGroup></ink>",
        annotation("truth", "hello"),
        annotation("language", "en-Latn"),
        annotation("direction", "ltr"),
        annotation("source", "synthetic"),
        annotation("truth", "مرحبا"),
        annotation("language", "ar-Arab"),
        annotation("direction", "rtl"),
        annotation("source", "synthetic"),
    );
    let v1 = profile::update(&plain, |_| {}).unwrap();
    let (_, p) = profile::read(&v1).unwrap();
    assert_eq!(p, Profile::default());
    assert!(v1.contains(r#""version":1"#));
    let v2 = profile::update(&plain, |p| p.version = 2).unwrap();
    assert_eq!(v2.replace(r#""version":2"#, r#""version":1"#), v1);
    let (doc, p) = profile::read(&v2).unwrap();
    assert_eq!(p.groups.len(), 2);
    assert_eq!(p.groups[1].id.as_deref(), Some("greeting-2"));
    assert_eq!(p.groups[1].strokes, 2..3);
    assert_eq!(p.truth_of(2), Some("مرحبا"));
    assert_eq!(p.direction_of(0), Some(Direction::Ltr));
    assert_eq!(p.direction_of(2), Some(Direction::Rtl));
    assert_eq!(p.truth, None);
    assert_eq!(p.sample_direction(doc.ink.strokes.len()), None);
}

/// A reader that supports only v1 refuses the v2 object, as any reader
/// refuses an unsupported version, and keeps the XML. Readers that ignore the
/// profile read the same ink and top-level annotations.
#[test]
fn readers_of_other_versions() {
    let v1: serde_json::Value =
        serde_json::from_str(include_str!("../../../schema/inkml-profile.v1.json")).unwrap();
    let v2: serde_json::Value =
        serde_json::from_str(include_str!("../../../schema/inkml-profile.v2.json")).unwrap();
    assert_eq!(v1["properties"]["version"]["const"], 1);
    assert_eq!(v2["properties"]["version"]["const"], 2);
    // The JSON objects differ only by their version.
    let mut same = v2.clone();
    same["properties"]["version"] = v1["properties"]["version"].clone();
    assert_eq!(
        v1["$defs"]["direction"]["enum"],
        v2["$defs"]["direction"]["enum"]
    );
    for key in ["$id", "title", "description", "$defs"] {
        same[key] = v1[key].clone();
    }
    assert_eq!(same, v1);
    // The mechanism a v1 reader applies to a v2 object.
    let newer = GROUPS.replacen("\"version\": 2", "\"version\": 3", 1);
    assert!(profile::read(&newer).is_err());
    assert!(profile::update(&newer, |_| {}).is_err());
    let (doc, original) = (read(&newer).unwrap(), read(GROUPS).unwrap());
    assert_eq!(
        (&doc.ink, &doc.trace_ids),
        (&original.ink, &original.trace_ids)
    );
    assert_eq!(doc.annotations.len(), original.annotations.len());
    assert_eq!(doc.annotation("direction"), Some("ltr"));
}
