use inkcommons_inkml::{read, write, Error};
use inkcommons_recognizer::{Ink, Point, Stroke};

#[test]
fn reads_default_format() {
    let doc = read(
        r#"<ink xmlns="http://www.w3.org/2003/InkML"><trace>0 0, 1 2, 3 4</trace><trace>5 5</trace></ink>"#,
    )
    .unwrap();
    assert_eq!(doc.ink.strokes.len(), 2);
    assert_eq!(doc.ink.strokes[0].points[2], Point::new(3.0, 4.0));
}

#[test]
fn reads_explicit_channels_and_annotations() {
    let doc = read(
        r#"<ink xmlns="http://www.w3.org/2003/InkML">
  <traceFormat><channel name="X"/><channel name="Y"/><channel name="T"/><channel name="F"/></traceFormat>
  <annotation type="truth">l&apos;été</annotation>
  <trace>1 2 10 0.5, 3 4 20 0.25</trace>
</ink>"#,
    )
    .unwrap();
    assert_eq!(doc.annotation("truth"), Some("l'été"));
    let p = doc.ink.strokes[0].points[1];
    assert_eq!(
        (p.x, p.y, p.t, p.pressure),
        (3.0, 4.0, Some(20.0), Some(0.25))
    );
}

#[test]
fn skips_unknown_channels() {
    let doc = read(
        r#"<ink><traceFormat><channel name="X"/><channel name="OA"/><channel name="Y"/></traceFormat><trace>1 9 2</trace></ink>"#,
    )
    .unwrap();
    assert_eq!(doc.ink.strokes[0].points[0], Point::new(1.0, 2.0));
}

#[test]
fn rejects_difference_encoding() {
    assert!(matches!(
        read(r#"<ink><trace>0 0, '1 1</trace></ink>"#),
        Err(Error::Unsupported(_))
    ));
}

#[test]
fn write_then_read_round_trips() {
    let mut point = Point::new(1.5, -2.25);
    point.t = Some(12.5);
    point.pressure = Some(0.5);
    let ink = Ink {
        strokes: vec![Stroke {
            points: vec![point, point],
        }],
    };
    let doc = read(&write(&ink, &[("truth", "a < b & c")])).unwrap();
    assert_eq!(doc.ink, ink);
    assert_eq!(doc.annotation("truth"), Some("a < b & c"));
}

#[test]
fn reads_the_fixtures() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../eval/fixtures");
    let mut seen = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "inkml") {
            let doc = read(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert!(doc.annotation("truth").is_some(), "{path:?}");
            assert!(doc.ink.point_count() > 10, "{path:?}");
            seen += 1;
        }
    }
    assert!(seen >= 3);
}

#[test]
fn numeric_character_references_are_resolved() {
    let doc = inkcommons_inkml::read(
        r#"<ink xmlns="http://www.w3.org/2003/InkML"><annotation type="truth">&#233;t&#xE9;</annotation><trace>0 0, 1 1</trace></ink>"#,
    )
    .unwrap();
    assert_eq!(doc.annotation("truth"), Some("été"));
}
