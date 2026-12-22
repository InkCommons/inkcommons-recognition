// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

use inkcommons_graphometry::{measure, MeasureError, Status};
use inkcommons_recognizer::{Ink, Point, Stroke};

fn stroke(points: &[(f32, f32)]) -> Stroke {
    Stroke {
        points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
    }
}
fn value(report: &inkcommons_graphometry::Report, name: &str) -> f64 {
    report.strokes[0]
        .measurements
        .iter()
        .find(|m| m.metric_id == name)
        .unwrap()
        .value
        .unwrap()
}
#[test]
fn known_polyline_and_unknown_channels() {
    let ink = Ink {
        strokes: vec![stroke(&[(0., 0.), (3., 4.), (6., 4.)])],
    };
    let result = measure(&ink, "synthetic", &[Some("t1".into())]).unwrap();
    assert_eq!(result.source.document_id, "synthetic");
    assert_eq!(result.strokes[0].trace_id.as_deref(), Some("t1"));
    assert_eq!(value(&result, "stroke.arc_length"), 8.);
    assert_eq!(value(&result, "stroke.bounding_box_width"), 6.);
    assert_eq!(value(&result, "stroke.bounding_box_height"), 4.);
    assert!((value(&result, "stroke.straightness") - 13_f64.sqrt() / 4.).abs() < 1e-12);
    for id in ["stroke.mean_velocity", "stroke.mean_pressure"] {
        let metric = result.strokes[0]
            .measurements
            .iter()
            .find(|m| m.metric_id == id)
            .unwrap();
        assert_eq!(metric.status, Status::Unavailable);
        assert_eq!(metric.value, None);
        assert!(metric.reason.is_some());
    }
}
#[test]
fn translation_and_scaling() {
    let one = measure(
        &Ink {
            strokes: vec![stroke(&[(0., 0.), (3., 4.), (6., 4.)])],
        },
        "a",
        &[],
    )
    .unwrap();
    let two = measure(
        &Ink {
            strokes: vec![stroke(&[(10., -5.), (16., 3.), (22., 3.)])],
        },
        "b",
        &[],
    )
    .unwrap();
    assert_eq!(
        value(&two, "stroke.arc_length"),
        2. * value(&one, "stroke.arc_length")
    );
    assert_eq!(
        value(&two, "stroke.straightness"),
        value(&one, "stroke.straightness")
    );
}
#[test]
fn degenerate_and_invalid_coordinates() {
    let one = measure(
        &Ink {
            strokes: vec![stroke(&[(1., 2.)])],
        },
        "dot",
        &[],
    )
    .unwrap();
    assert_eq!(value(&one, "stroke.arc_length"), 0.);
    let straight = one.strokes[0]
        .measurements
        .iter()
        .find(|m| m.metric_id == "stroke.straightness")
        .unwrap();
    assert_eq!(straight.status, Status::Unavailable);
    let ink = Ink {
        strokes: vec![stroke(&[(f32::NAN, 0.)])],
    };
    assert_eq!(
        measure(&ink, "bad", &[]),
        Err(MeasureError::NonFiniteCoordinate {
            stroke: 0,
            point: 0
        })
    );
}
#[test]
fn parsed_ink_keeps_source_id_and_never_promotes_time_or_pressure() {
    let xml =
        r##"<ink xmlns="http://www.w3.org/2003/InkML"><trace xml:id="a">0 0, 3 4</trace></ink>"##;
    let doc = inkcommons_inkml::read(xml).unwrap();
    let report = measure(&doc.ink, "case", &doc.trace_ids).unwrap();
    assert_eq!(report.strokes[0].trace_id.as_deref(), Some("a"));
    assert_eq!(value(&report, "stroke.arc_length"), 5.);
    let json = serde_json::to_string(&report).unwrap();
    assert!(json.contains("unavailable"));
    assert!(json.contains("source_unit"));
}

#[test]
fn recorded_channels_are_not_assumed_calibrated() {
    let mut trace = stroke(&[(0., 0.), (3., 4.)]);
    trace.points[0].t = Some(10.);
    trace.points[1].t = Some(12.);
    trace.points[0].pressure = Some(0.2);
    trace.points[1].pressure = Some(0.8);
    let ink = Ink {
        strokes: vec![trace],
    };
    let report = measure(&ink, "unverified", &[]).unwrap();
    for id in ["stroke.mean_velocity", "stroke.mean_pressure"] {
        let metric = report.strokes[0]
            .measurements
            .iter()
            .find(|m| m.metric_id == id)
            .unwrap();
        assert_eq!(metric.status, Status::Unavailable);
        assert_eq!(metric.value, None);
    }
}

#[test]
fn invalid_document_and_surplus_identifiers_are_rejected() {
    let ink = Ink::default();
    assert_eq!(measure(&ink, " ", &[]), Err(MeasureError::EmptyDocumentId));
    assert_eq!(
        measure(&ink, "valid", &[Some("orphan".into())]),
        Err(MeasureError::TooManyTraceIds)
    );
}

#[test]
fn channel_unavailability_reasons_distinguish_missing_and_incomplete() {
    let mut trace = stroke(&[(0., 0.), (3., 4.)]);
    trace.points[0].t = Some(10.);
    let report = measure(
        &Ink {
            strokes: vec![trace],
        },
        "sample",
        &[],
    )
    .unwrap();
    let find = |id| {
        report.strokes[0]
            .measurements
            .iter()
            .find(|m| m.metric_id == id)
            .unwrap()
    };
    assert_eq!(
        find("stroke.mean_velocity").reason,
        Some("incomplete_time_channel")
    );
    assert_eq!(
        find("stroke.mean_pressure").reason,
        Some("missing_pressure_channel")
    );
}
