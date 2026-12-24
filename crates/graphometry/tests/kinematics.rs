// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

use inkcommons_graphometry::{measure, measure_with_time, Status, TimeUnit};
use inkcommons_recognizer::{Ink, Point, Stroke};

fn ink(times: &[Option<f32>]) -> Ink {
    let xy = [(0., 0.), (3., 4.), (6., 4.)];
    let points = times
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let mut p = Point::new(xy[i].0, xy[i].1);
            p.t = *t;
            p
        })
        .collect();
    Ink {
        strokes: vec![Stroke { points }],
    }
}
fn metric<'a>(
    report: &'a inkcommons_graphometry::Report,
    name: &str,
) -> &'a inkcommons_graphometry::Measurement {
    report.strokes[0]
        .measurements
        .iter()
        .find(|m| m.metric_id == name)
        .unwrap()
}
#[test]
fn verified_milliseconds_and_seconds_give_same_speed() {
    let ms = ink(&[Some(0.), Some(1000.), Some(3000.)]);
    let sec = ink(&[Some(0.), Some(1.), Some(3.)]);
    let a = measure_with_time(&ms, "ms", &[], TimeUnit::Milliseconds).unwrap();
    let b = measure_with_time(&sec, "s", &[], TimeUnit::Seconds).unwrap();
    assert_eq!(a.source.time_unit, Some(TimeUnit::Milliseconds));
    assert_eq!(metric(&a, "stroke.duration").value, Some(3.0));
    assert_eq!(metric(&a, "stroke.duration").unit, Some("s"));
    let speed = metric(&a, "stroke.mean_velocity");
    assert_eq!(speed.status, Status::Estimated);
    assert_eq!(speed.unit, Some("source_unit/s"));
    assert!((speed.value.unwrap() - 8.0 / 3.0).abs() < 1e-12);
    assert_eq!(speed.value, metric(&b, "stroke.mean_velocity").value);
    assert_eq!(
        metric(
            &measure(&ms, "unverified", &[]).unwrap(),
            "stroke.mean_velocity"
        )
        .status,
        Status::Unavailable
    );
}
#[test]
fn invalid_timestamps_do_not_create_values() {
    for (times, reason) in [
        (vec![Some(0.), Some(0.), Some(1.)], "non_increasing_time"),
        (vec![Some(2.), Some(1.), Some(3.)], "non_increasing_time"),
        (vec![Some(0.), None, Some(1.)], "incomplete_time_channel"),
        (vec![Some(0.), Some(f32::NAN), Some(1.)], "non_finite_time"),
        (vec![None, None, None], "missing_time_channel"),
        (vec![Some(0.)], "insufficient_time_points"),
    ] {
        let report = measure_with_time(&ink(&times), "case", &[], TimeUnit::Milliseconds).unwrap();
        for name in ["stroke.duration", "stroke.mean_velocity"] {
            let m = metric(&report, name);
            assert_eq!(m.status, Status::Unavailable);
            assert_eq!(m.value, None);
            assert_eq!(m.reason, Some(reason));
        }
    }
}
#[test]
fn clocks_are_checked_per_stroke_and_never_used_for_pen_up_pauses() {
    let mut both = ink(&[Some(100.), Some(200.), Some(300.)]);
    both.strokes
        .push(ink(&[Some(0.), Some(100.), Some(200.)]).strokes.remove(0));
    let report = measure_with_time(&both, "separate", &[], TimeUnit::Milliseconds).unwrap();
    assert_eq!(report.strokes.len(), 2);
    for stroke in &report.strokes {
        let duration = stroke
            .measurements
            .iter()
            .find(|m| m.metric_id == "stroke.duration")
            .unwrap();
        assert!((duration.value.unwrap() - 0.2).abs() < 1e-12);
    }
}
