// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

use inkcommons_graphometry::{measure, Measurement, Status};
use inkcommons_recognizer::{Ink, Point, Stroke};

fn report(points: &[(f32, f32)]) -> inkcommons_graphometry::Report {
    let ink = Ink {
        strokes: vec![Stroke {
            points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        }],
    };
    measure(&ink, "synthetic", &[]).unwrap()
}
fn metric<'a>(r: &'a inkcommons_graphometry::Report, name: &str) -> &'a Measurement {
    r.strokes[0]
        .measurements
        .iter()
        .find(|m| m.metric_id == name)
        .unwrap()
}
#[test]
fn right_angle_and_coordinate_orientation() {
    let r = report(&[(0., 0.), (1., 0.), (1., 1.)]);
    let signed = metric(&r, "stroke.signed_turning_angle");
    let unsigned = metric(&r, "stroke.unsigned_turning_angle");
    assert_eq!(signed.status, Status::Estimated);
    assert_eq!(signed.unit, Some("rad"));
    assert!((signed.value.unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    assert_eq!(signed.value, unsigned.value);
    let inverted = report(&[(0., 0.), (1., 0.), (1., -1.)]);
    assert!(
        (metric(&inverted, "stroke.signed_turning_angle")
            .value
            .unwrap()
            + std::f64::consts::FRAC_PI_2)
            .abs()
            < 1e-12
    );
}
#[test]
fn duplicate_points_and_transformations() {
    let one = report(&[(0., 0.), (0., 0.), (2., 0.), (2., 3.)]);
    let two = report(&[(10., 5.), (10., 5.), (14., 5.), (14., 11.)]);
    for id in [
        "stroke.signed_turning_angle",
        "stroke.unsigned_turning_angle",
    ] {
        assert_eq!(metric(&one, id).value, metric(&two, id).value);
    }
}
#[test]
fn exact_reversal_is_unsigned_but_signed_ambiguous() {
    let r = report(&[(0., 0.), (1., 0.), (0., 0.)]);
    let signed = metric(&r, "stroke.signed_turning_angle");
    assert_eq!(signed.status, Status::Unavailable);
    assert_eq!(signed.reason, Some("opposite_direction_ambiguous"));
    assert!(
        (metric(&r, "stroke.unsigned_turning_angle").value.unwrap() - std::f64::consts::PI).abs()
            < 1e-12
    );
}
#[test]
fn point_or_one_segment_has_no_turn() {
    for points in [&[(1., 1.)][..], &[(0., 0.), (1., 0.)][..]] {
        let r = report(points);
        for id in [
            "stroke.signed_turning_angle",
            "stroke.unsigned_turning_angle",
        ] {
            let m = metric(&r, id);
            assert_eq!(m.status, Status::Unavailable);
            assert_eq!(m.reason, Some("insufficient_nonzero_segments"));
        }
    }
}

#[test]
fn signed_and_absolute_turns_capture_different_features() {
    let r = report(&[(0., 0.), (1., 0.), (1., 1.), (2., 1.)]);
    let signed = metric(&r, "stroke.signed_turning_angle");
    let unsigned = metric(&r, "stroke.unsigned_turning_angle");
    assert!(signed.value.unwrap().abs() < 1e-12);
    assert!((unsigned.value.unwrap() - std::f64::consts::PI).abs() < 1e-12);
}
