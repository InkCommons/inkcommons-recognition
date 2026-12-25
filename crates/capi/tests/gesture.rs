//! Gesture comparison through the C interface with supplied truth spans:
//! the report equals `inkcommons_gesture::compare`, and no engine is needed.
use inkcommons::*;
use inkcommons_cursive::{export_inkml, layout_french_hand, FrenchHand, FrenchStyle};
use inkcommons_gesture::{compare, Bar, Settings};
use inkcommons_inkml::profile;
use serde_json::{json, Value};
use std::ptr::{null, null_mut};

fn call(request: &Value) -> (i32, Value) {
    let bytes = serde_json::to_vec(request).unwrap();
    let (mut ptr, mut len) = (null_mut(), 0usize);
    // SAFETY: valid request bytes and output pointers; engine may be null.
    let code = unsafe {
        inkcommons_compare_gesture(null(), bytes.as_ptr(), bytes.len(), &mut ptr, &mut len)
    };
    // SAFETY: the library wrote a reply of this length.
    let reply = serde_json::from_slice(unsafe { std::slice::from_raw_parts(ptr, len) }).unwrap();
    // SAFETY: released once, unmodified.
    unsafe { inkcommons_reply_free(ptr, len) };
    (code, reply)
}

/// A seeded line with its bar reversed, and the request for it.
fn reversed_t() -> (String, Value) {
    let hand = FrenchHand::Ecole;
    let mut p = layout_french_hand("lit", 7, &hand.pen(), &FrenchStyle::default(), hand).unwrap();
    let i = p.iter().rposition(|q| q.pen_down == 0).unwrap();
    p[i..].reverse();
    p[i].pen_down = 0;
    p.last_mut().unwrap().pen_down = 1;
    let xml = export_inkml("lit", &p, hand.name(), 7, "fr").unwrap();
    let (_, annotations) = profile::read(&xml).unwrap();
    let request = json!({
        "version": 1, "ink": {"inkml": xml}, "text": "lit", "hand": "ecole", "seed": 7,
        "spans": annotations.truth_spans,
    });
    (xml, request)
}

#[test]
fn supplied_spans_equal_the_direct_comparison() {
    let (xml, mut request) = reversed_t();
    let (doc, annotations) = profile::read(&xml).unwrap();
    let direct = |settings: &Settings| {
        serde_json::to_value(
            compare(
                &doc.ink,
                "lit",
                &annotations.truth_spans,
                FrenchHand::Ecole,
                7,
                settings,
            )
            .unwrap(),
        )
        .unwrap()
    };
    let (code, report) = call(&request);
    assert_eq!(code, OK, "{report}");
    assert_eq!(report, direct(&Settings::default()));
    assert_eq!(report["version"], 4);
    // The automatic crossbar accepts the reversed bar; an explicit one flags it.
    assert!(report["characters"][2]["findings"]
        .as_array()
        .unwrap()
        .is_empty());
    request["settings"] = json!({"writer": {"crossbar": "left-to-right"}});
    let (code, strict) = call(&request);
    assert_eq!(code, OK, "{strict}");
    let mut settings = Settings::default();
    settings.writer.crossbar = Some(Bar::LeftToRight);
    assert_eq!(strict, direct(&settings));
    assert_eq!(
        strict["characters"][2]["findings"][0]["kind"],
        "strokeDirection"
    );
}

#[test]
fn refusals() {
    let (_, request) = reversed_t();
    let with = |key: &str, value: Value| {
        let mut r = request.clone();
        r[key] = value;
        r
    };
    let mut unknown = request.clone();
    unknown["extra"] = json!(true);
    for (r, status) in [
        (with("hand", json!("Ecole")), INVALID_REQUEST),
        (with("version", json!(2)), UNSUPPORTED_VERSION),
        (unknown, INVALID_REQUEST),
        (
            with("settings", json!({"writer": {"crossbar": "up"}})),
            INVALID_REQUEST,
        ),
        (with("text", json!("")), FAILED),
        (
            with(
                "spans",
                json!([{"kind": "character", "chars": {"start": 0, "end": 1},
                        "ink": [{"stroke": 9, "start": 0, "end": 1}]}]),
            ),
            FAILED,
        ),
    ] {
        let (code, reply) = call(&r);
        assert_eq!(code, status, "{r} {reply}");
        assert!(reply["error"].is_string());
    }
}
