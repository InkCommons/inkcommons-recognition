//! Synthesis through the C interface: one line equals the engine's own
//! export, longer texts are wrapped like the style preview (#340).
use inkcommons::*;
use inkcommons_cursive::{export_inkml, layout_french_hand, FrenchHand, FrenchStyle};
use inkcommons_inkml::profile;
use serde_json::{json, Value};
use std::ptr::{null, null_mut};

fn call(request: &Value) -> (i32, Value) {
    let bytes = serde_json::to_vec(request).unwrap();
    let (mut ptr, mut len) = (null_mut(), 0usize);
    // SAFETY: valid request bytes and output pointers; engine may be null.
    let code =
        unsafe { inkcommons_synthesize(null(), bytes.as_ptr(), bytes.len(), &mut ptr, &mut len) };
    // SAFETY: the library wrote a reply of this length.
    let reply = serde_json::from_slice(unsafe { std::slice::from_raw_parts(ptr, len) }).unwrap();
    // SAFETY: released once, unmodified.
    unsafe { inkcommons_reply_free(ptr, len) };
    (code, reply)
}

fn inkml(text: &str, hand: &str, seed: u64) -> String {
    let (code, reply) = call(&json!({"version": 1, "text": text, "hand": hand, "seed": seed}));
    assert_eq!(code, OK, "{reply}");
    reply["inkml"].as_str().unwrap().to_owned()
}

#[test]
fn one_line_is_the_engine_export() {
    for hand in FrenchHand::ALL {
        let text = "Déjà l’été, 12 ça.";
        let points =
            layout_french_hand(text, 5, &hand.pen(), &FrenchStyle::default(), hand).unwrap();
        let expected = export_inkml(text, &points, hand.name(), 5, "fr").unwrap();
        assert_eq!(inkml(text, hand.name(), 5), expected, "{}", hand.name());
    }
}

#[test]
fn wraps_like_the_style_preview() {
    let text = "mot ".repeat(125);
    let wrapped = lines(&text, LINE_WIDTH);
    assert!(wrapped.len() > 1 && wrapped.iter().all(|l| l.chars().count() <= LINE_WIDTH));
    assert_eq!(wrapped.join(" "), text.trim_end());
    assert_eq!(
        lines("un\r\n\r\ndeux trois\n\n", 60),
        ["un", "", "deux trois"]
    );
    let long = "a".repeat(200);
    let cut = lines(&long, 60);
    assert_eq!(cut.iter().map(|l| l.len()).collect::<Vec<_>>(), [128, 72]);
}

#[test]
fn long_texts_stack_lines_with_their_truth() {
    let text = "Le petit chat dort sur le tapis du salon pendant que la pluie tombe.\n\nIl rêve.";
    let request = json!({"version": 1, "text": text, "hand": "ecole", "seed": 3, "lineWidth": 30});
    let (code, reply) = call(&request);
    assert_eq!(code, OK, "{reply}");
    let page: Vec<String> = serde_json::from_value(reply["lines"].clone()).unwrap();
    assert_eq!(page, lines(text, 30));
    assert!(page.iter().any(String::is_empty));
    let xml = reply["inkml"].as_str().unwrap();
    let (doc, p) = profile::read(xml).unwrap();
    assert_eq!(p.truth.as_deref(), Some(page.join("\n").as_str()));
    assert_eq!(
        (p.hand.as_deref(), p.seed, p.language.as_deref()),
        (Some("ecole"), Some(3), Some("fr"))
    );
    // Every letter except spaces and newlines has a span.
    let inked = page
        .join("\n")
        .chars()
        .filter(|c| !c.is_whitespace())
        .count();
    assert_eq!(p.truth_spans.len(), inked);
    // The first line is the one-line layout of its own text and seed.
    let first = inkml(&page[0], "ecole", 3);
    let (alone, _) = profile::read(&first).unwrap();
    let n = alone.ink.strokes.len();
    assert_eq!(doc.ink.strokes[..n], alone.ink.strokes[..]);
    // Later lines are lower on the page and later in time.
    let bottom =
        |s: &inkcommons_recognizer::Stroke| s.points.iter().map(|q| q.y).fold(f32::MIN, f32::max);
    let top =
        |s: &inkcommons_recognizer::Stroke| s.points.iter().map(|q| q.y).fold(f32::MAX, f32::min);
    let last_time = |s: &inkcommons_recognizer::Stroke| s.points.last().and_then(|q| q.t).unwrap();
    let rest = &doc.ink.strokes[n..];
    assert!(
        rest.iter().map(top).fold(f32::MAX, f32::min)
            > alone
                .ink
                .strokes
                .iter()
                .map(bottom)
                .fold(f32::MIN, f32::max)
                - 1.0
    );
    assert!(rest
        .iter()
        .all(|s| s.points[0].t.unwrap() > last_time(&alone.ink.strokes[n - 1])));
}

#[test]
fn deterministic_per_seed() {
    let text = "Une phrase un peu longue pour tenir sur deux lignes de texte, au moins.";
    assert_eq!(
        inkml(text, "traditionnelle", 9),
        inkml(text, "traditionnelle", 9)
    );
    assert_ne!(
        inkml(text, "traditionnelle", 9),
        inkml(text, "traditionnelle", 10)
    );
}

#[test]
fn refusals() {
    let base = json!({"version": 1, "text": "bonjour", "hand": "ecole", "seed": 1});
    let with = |key: &str, value: Value| {
        let mut r = base.clone();
        r[key] = value;
        call(&r)
    };
    assert_eq!(with("hand", json!("cursive")).0, INVALID_REQUEST);
    assert_eq!(with("lineWidth", json!(0)).0, INVALID_REQUEST);
    assert_eq!(with("lineWidth", json!(129)).0, INVALID_REQUEST);
    assert_eq!(with("lineSpacing", json!(1.0)).0, INVALID_REQUEST);
    assert_eq!(with("language", json!("not a tag!")).0, FAILED);
    assert_eq!(with("text", json!("   \n ")).0, FAILED);
    let (code, reply) = with("text", json!("☃"));
    assert_eq!(code, FAILED);
    assert!(reply["error"].as_str().unwrap().contains("line 1"));
    assert_eq!(with("version", json!(2)).0, UNSUPPORTED_VERSION);
    assert_eq!(with("unknown", json!(1)).0, INVALID_REQUEST);
}
