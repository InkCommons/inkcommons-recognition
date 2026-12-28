#![cfg(feature = "profile")]

use inkcommons_inkml::{profile, read};
use inkcommons_recognizer::{Recognition, SpanKind};

const PARTIAL: &str = include_str!("../../../schema/examples/recognition-result.partial.json");
const FINAL: &str = include_str!("../../../schema/examples/recognition-result.fr.json");
const ETE: &str = include_str!("../../../eval/fixtures/connected-ete.inkml");

fn example() -> &'static str {
    include_str!("../../../docs/spec/inkml-profile.md")
        .split_once("```xml\n")
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0
}

#[test]
fn worked_example_checks_both_alignments_and_optional_ids() {
    let (doc, p) = profile::read(example()).unwrap();
    assert_eq!(doc.trace_ids, [None, Some("dot".into())]);
    assert_eq!(p.truth.as_deref(), Some("i"));
    assert_eq!(p.source.as_deref(), Some("synthetic example"));
    assert_eq!(p.seed, Some(7));
    assert_eq!(p.language.as_deref(), Some("fr"));
    let result = p.recognition.as_ref().unwrap();
    assert_eq!(result.language, "fr-FR");
    assert_eq!(result.candidates.len(), 2);
    assert_eq!(result.best().unwrap().spans, p.truth_spans);
    assert_eq!(p.truth_spans[0].ink[1].stroke, 1);
    let compact = profile::update(example(), |_| {}).unwrap();
    assert_eq!(profile::read(&compact).unwrap().1, p);
    assert_eq!(profile::update(&compact, |_| {}).unwrap(), compact);
}

#[test]
fn compact_idless_editor_ink_survives_partial_final_and_discard() {
    let original = r##"<ink xmlns="http://www.w3.org/2003/InkML"><definitions><brush xml:id="pwo-brush-1"><brushProperty name="width" value="2"/></brush></definitions><traceFormat><channel name="X"/><channel name="Y"/><channel name="F" min="0" max="1"/></traceFormat><trace brushRef="#pwo-brush-1">0 0 .1,0 1 .2,1 1 .3,1 0 .4,2 0 .5,2 1 .6,3 1 .7,3 0 .8,4 1 .9</trace><trace brushRef="#pwo-brush-1">5 1 .7,6 0 .6,7 1 .5,6 1 .4,6 2 .3</trace></ink>"##;
    let partial: Recognition = serde_json::from_str(PARTIAL).unwrap();
    let xml = profile::update(original, |p| p.recognition = Some(partial.clone())).unwrap();
    let (doc, p) = profile::read(&xml).unwrap();
    assert_eq!(p.recognition, Some(partial.clone()));
    assert_eq!(doc.trace_ids, [None, None]);
    assert!(xml.contains(r#""traceIds":[]"#));
    assert_eq!(doc.ink.strokes[0].points[0].pressure, Some(0.1));
    let mut final_result = partial;
    final_result.candidates.clear();
    final_result.partial = false;
    let xml = profile::update(&xml, |p| p.recognition = Some(final_result.clone())).unwrap();
    assert_eq!(
        profile::read(&xml).unwrap().1.recognition,
        Some(final_result)
    );
    let xml = profile::update(&xml, |p| p.recognition = None).unwrap();
    assert!(profile::read(&xml).unwrap().1.recognition.is_none());
    assert_eq!(xml.matches("inkcommons-profile").count(), 1);
    assert!(xml.ends_with(original.split_once("<definitions>").unwrap().1));
}

#[test]
fn mixed_editor_contexts_and_views_do_not_shift_links() {
    let original = r##"<?xml version="1.0" encoding="UTF-8"?>
<i:ink xmlns:i="http://www.w3.org/2003/InkML" xmlns:f="urn:example">
  <!-- preserve this -->
  <i:definitions>
    <i:traceFormat xml:id="pwo-XYFT"><i:channel name="X"/><i:channel name="Y"/><i:channel name="F"/><i:channel name="T"/></i:traceFormat>
    <i:context xml:id="timed" traceFormatRef="#pwo-XYFT"/>
    <i:context xml:id="xy"><i:traceFormat><i:channel name="X"/><i:channel name="Y"/></i:traceFormat></i:context>
  </i:definitions>
  <i:annotation type="other">A &amp; B</i:annotation>
  <i:annotationXML><f:custom><i:trace>9 9</i:trace></f:custom></i:annotationXML>
  <i:traceGroup contextRef="#timed">
    <i:annotation type="truth">local</i:annotation>
    <i:trace timeOffset="42"><![CDATA[1 2 .5 7, 3 4 .4 8]]></i:trace>
    <i:traceGroup><i:trace xml:id="a" contextRef="#xy">5 6</i:trace></i:traceGroup>
  </i:traceGroup>
  <i:traceView traceDataRef="#a"/>
  <i:trace>7 8</i:trace>
</i:ink>"##;
    let annotated = profile::update(original, |_| {}).unwrap();
    let (doc, p) = profile::read(&annotated).unwrap();
    assert_eq!(p, profile::Profile::default());
    assert_eq!(doc.trace_ids, [None, Some("a".into()), None]);
    let first = &doc.ink.strokes[0].points[0];
    assert_eq!((first.t, first.pressure), (Some(7.), Some(0.5)));
    assert_eq!(doc.ink.strokes[1].points[0].x, 5.);
    assert_eq!(doc.ink.strokes[2].points[0].x, 7.);
    let (before, after) = annotated
        .split_once("<i:annotation type=\"inkcommons-profile\"")
        .unwrap();
    let (_, after) = after.split_once("</i:annotation>\n  ").unwrap();
    assert_eq!(format!("{before}{after}"), original);
}

#[test]
fn generated_truth_is_separate_from_ranked_predictions() {
    let result: Recognition = serde_json::from_str(FINAL).unwrap();
    let xml = profile::update(ETE, |p| p.recognition = Some(result.clone())).unwrap();
    let (doc, p) = profile::read(&xml).unwrap();
    assert_eq!(p.recognition, Some(result));
    assert_eq!(p.hand.as_deref(), Some("connected"));
    assert_eq!(p.truth_spans.len(), 3);
    assert_eq!(p.truth_spans[0].kind, SpanKind::Character);
    assert_eq!(p.truth_spans[0].ink[1].stroke, 1);
    assert_eq!(doc.ink, read(ETE).unwrap().ink);
    assert_eq!(
        profile::update(&xml, |p| p.recognition = None).unwrap(),
        ETE
    );
    for fixture in [
        include_str!("../../../eval/fixtures/ecole-bonjour.inkml"),
        include_str!("../../../eval/fixtures/everyday-hello-world.inkml"),
        ETE,
    ] {
        let (doc, p) = profile::read(fixture).unwrap();
        assert!(p.recognition.is_none());
        assert_eq!(
            p.truth_spans
                .iter()
                .flat_map(|s| &s.ink)
                .map(|r| (r.end - r.start) as usize)
                .sum::<usize>(),
            doc.ink.point_count()
        );
    }
}

#[test]
fn preserve_exact_text_and_maximum_seed() {
    let ink = r#"<ink xmlns="http://www.w3.org/2003/InkML"><annotation type="truth"> &#xE9;<![CDATA[ & ]]></annotation><trace>0 0</trace></ink>"#;
    let xml = profile::update(ink, |p| {
        assert_eq!(p.truth.as_deref(), Some(" é & "));
        p.truth = Some(" \r\ne\u{301}<𝓐>&]]> ".into());
        p.seed = Some(u64::MAX);
    })
    .unwrap();
    let (_, p) = profile::read(&xml).unwrap();
    assert_eq!(p.truth.as_deref(), Some(" \r\ne\u{301}<𝓐>&]]> "));
    assert_eq!(p.seed, Some(u64::MAX));
    let xml = profile::update(&xml, |p| p.truth = Some(String::new())).unwrap();
    assert_eq!(profile::read(&xml).unwrap().1.truth.as_deref(), Some(""));
    let xml = profile::update(&xml, |p| p.truth = None).unwrap();
    assert!(profile::read(&xml).unwrap().1.truth.is_none());
}

#[test]
fn reject_invalid_or_stale_profiles_without_overwriting_them() {
    for (from, to) in [
        (r#""version": 1"#, r#""version": 3"#),
        (r#""version": 1"#, r#""version": 0"#),
        (r#""version": 1, "partial""#, r#""version": 2, "partial""#),
        ("application/json", "unknown"),
        (
            r#""traceIds": [null, "dot"]"#,
            r#""traceIds": ["letter", null]"#,
        ),
        ("1 2, 1 4", "1 2"),
        (r#""stroke":1"#, r#""stroke":2"#),
        (r#""chars":{"start":0,"end":1}"#, r#""chars":[0,1]"#),
        (r#""score":0.91"#, r#""score":0.01"#),
        (r#""truthSpans":"#, r#""extra":1, "truthSpans":"#),
        ("type=\"truth\"", "type=\"other\""),
        ("type=\"source\"", "type=\"truth\""),
        (">7<", ">18446744073709551616<"),
        (">fr<", ">fr_FR<"),
    ] {
        let bad = example().replacen(from, to, 1);
        assert_ne!(bad, example());
        assert!(read(&bad).is_ok());
        assert!(profile::read(&bad).is_err(), "{from}");
        assert!(profile::update(&bad, |_| {}).is_err(), "{from}");
    }
    let duplicate = example().replace("xml:id=\"dot\"", "xml:id=\"letter\"");
    assert!(profile::read(&duplicate).is_err());
    assert!(profile::update(example(), |p| p.truth_spans[0].chars = 1..2).is_err());
    assert!(profile::update(example(), |p| {
        let result = p.recognition.as_mut().unwrap();
        result.candidates[0].spans[0].ink[0].end = 3;
    })
    .is_err());
    assert!(profile::update(example(), |p| p.truth = Some("\0".into())).is_err());
}

#[test]
fn json_is_xml_text_and_all_profile_keys_are_required() {
    let candidate = " <a>&]]>\r\n\u{ffff} ";
    let updated = profile::update(example(), |p| {
        let result = p.recognition.as_mut().unwrap();
        result.candidates[1].text = candidate.into();
    })
    .unwrap();
    let result = profile::read(&updated).unwrap().1.recognition.unwrap();
    assert_eq!(result.candidates[1].text, candidate);

    let ink = r#"<ink xmlns="http://www.w3.org/2003/InkML"><trace>0 0</trace></ink>"#;
    let xml = profile::update(ink, |_| {}).unwrap();
    for invalid in [
        xml.replace(r#","recognition":null"#, ""),
        xml.replace(r#""version":1"#, r#""version":1,"version":1"#),
    ] {
        assert_ne!(xml, invalid);
        assert!(profile::read(&invalid).is_err());
    }
}

#[test]
fn reordered_equal_length_traces_fail_the_id_check() {
    let original = r#"<ink xmlns="http://www.w3.org/2003/InkML"><trace xml:id="a">0 0</trace><trace xml:id="b">1 1</trace></ink>"#;
    let xml = profile::update(original, |_| {}).unwrap();
    let reordered = xml.replace(
        r#"<trace xml:id="a">0 0</trace><trace xml:id="b">1 1</trace>"#,
        r#"<trace xml:id="b">1 1</trace><trace xml:id="a">0 0</trace>"#,
    );
    assert!(read(&reordered).is_ok());
    assert!(profile::read(&reordered).is_err());
}

/// A capture document's context timestamp (docs/spec/inkml-profile.md,
/// capture context and start time) survives a profile update untouched.
#[test]
fn updates_keep_the_capture_context_timestamp() {
    let stamp = "    <timestamp xml:id=\"start\" timeString=\"2026-12-19T09:00:00.000Z\"/>\n";
    let source = format!(
        "<ink xmlns=\"http://www.w3.org/2003/InkML\">\n  <context>\n    <traceFormat>\n      \
         <channel name=\"X\" type=\"decimal\"/>\n      <channel name=\"Y\" type=\"decimal\"/>\n    \
         </traceFormat>\n{stamp}  </context>\n  <trace xml:id=\"t0\">0 0, 1 1</trace>\n</ink>\n"
    );
    let updated = profile::update(&source, |p| p.truth = Some("a".into())).unwrap();
    assert!(updated.contains(stamp), "{updated}");
    let (doc, profile) = profile::read(&updated).unwrap();
    assert_eq!(doc.timestamp.as_deref(), Some("2026-12-19T09:00:00.000Z"));
    assert_eq!(profile.truth.as_deref(), Some("a"));
}

/// ADR 0040: the optional document-level `direction` annotation.
#[test]
fn every_direction_token_reads_and_round_trips() {
    let (_, p) = profile::read(example()).unwrap();
    assert_eq!(p.direction, Some(profile::Direction::Ltr));
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../../../schema/inkml-profile.v1.json")).unwrap();
    let tokens: Vec<&str> = profile::Direction::ALL.map(|d| d.as_str()).to_vec();
    assert_eq!(
        schema["$defs"]["direction"]["enum"],
        serde_json::json!(tokens)
    );
    assert_eq!(tokens, ["ltr", "rtl", "vertical-rl", "vertical-lr"]);
    for direction in profile::Direction::ALL {
        let token = direction.as_str();
        assert_eq!(profile::Direction::from_token(token), Some(direction));
        assert_eq!(direction.to_string(), token);
        let xml = example().replacen(">ltr<", &format!(">{token}<"), 1);
        let (doc, p) = profile::read(&xml).unwrap();
        assert_eq!(p.direction, Some(direction));
        // Truth, spans and ordinals stay in logical order.
        assert_eq!(p.truth.as_deref(), Some("i"));
        assert_eq!(p.truth_spans[0].ink[1].stroke, 1);
        assert_eq!(doc.ink, read(example()).unwrap().ink);
        let compact = profile::update(&xml, |_| {}).unwrap();
        assert!(compact.contains(&format!(">{token}</annotation>")));
        assert_eq!(profile::read(&compact).unwrap().1, p);
        assert_eq!(profile::update(&compact, |_| {}).unwrap(), compact);
        let ink = r#"<ink xmlns="http://www.w3.org/2003/InkML"><trace>0 0</trace></ink>"#;
        let written = profile::update(ink, |p| p.direction = Some(direction)).unwrap();
        assert!(written.contains(&format!(
            r#"<annotation type="direction">{token}</annotation>"#
        )));
        assert_eq!(
            profile::read(&written).unwrap().1.direction,
            Some(direction)
        );
    }
}

#[test]
fn absent_direction_is_unspecified_and_ignored_by_ink_readers() {
    let without = example().replacen("  <annotation type=\"direction\">ltr</annotation>\n", "", 1);
    assert_ne!(without, example());
    let (doc, p) = profile::read(&without).unwrap();
    assert_eq!(p.direction, None);
    let (with_doc, with) = profile::read(example()).unwrap();
    assert_eq!(doc.ink, with_doc.ink);
    assert_eq!(doc.trace_ids, with_doc.trace_ids);
    assert_eq!(
        profile::Profile {
            direction: None,
            ..with.clone()
        },
        p
    );
    // Generic reading gives the same ink with or without the annotation.
    assert_eq!(read(&without).unwrap().ink, read(example()).unwrap().ink);
    // Clearing the direction removes only its annotation.
    let cleared = profile::update(example(), |p| p.direction = None).unwrap();
    assert!(!cleared.contains("type=\"direction\""));
    assert_eq!(profile::read(&cleared).unwrap().1, p);
}

#[test]
fn repeated_or_unknown_directions_are_refused_without_overwriting() {
    let line = "<annotation type=\"direction\">ltr</annotation>";
    let repeated = example().replacen(line, &format!("{line}\n  {line}"), 1);
    let conflicting = example().replacen(
        line,
        &format!("{line}\n  <annotation type=\"direction\">rtl</annotation>"),
        1,
    );
    let mut bad = vec![repeated, conflicting];
    for token in [
        "",
        " ltr",
        "ltr ",
        "LTR",
        "Rtl",
        "ttb",
        "vertical",
        "vertical_rl",
        "horizontal-tb",
        "auto",
    ] {
        bad.push(example().replacen(">ltr<", &format!(">{token}<"), 1));
    }
    for xml in bad {
        assert_ne!(xml, example());
        assert!(read(&xml).is_ok(), "{xml}");
        assert!(profile::read(&xml).is_err(), "{xml}");
        assert!(profile::update(&xml, |_| {}).is_err(), "{xml}");
        assert!(profile::update(&xml, |p| p.direction = None).is_err());
    }
    for token in ["", "LTR", "ttb"] {
        assert_eq!(profile::Direction::from_token(token), None);
    }
}

/// A `direction` inside a group is a nested annotation, outside profile v1:
/// it neither sets nor conflicts with the document value.
#[test]
fn nested_direction_stays_outside_profile_v1() {
    let xml = example().replacen(
        "<traceGroup xml:id=\"letter\">",
        "<traceGroup xml:id=\"letter\">\n    <annotation type=\"direction\">rtl</annotation>",
        1,
    );
    assert_ne!(xml, example());
    let (doc, p) = profile::read(&xml).unwrap();
    assert_eq!(p.direction, Some(profile::Direction::Ltr));
    assert_eq!(doc.ink, read(example()).unwrap().ink);
}
