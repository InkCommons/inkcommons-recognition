use inkcommons_recognizer::preprocess::{normalize_height, resample};
use inkcommons_recognizer::{Ink, Point, Stroke};

fn line(points: &[(f32, f32)]) -> Ink {
    Ink {
        strokes: vec![Stroke {
            points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        }],
    }
}

#[test]
fn resample_spaces_points_evenly_and_keeps_ends() {
    let ink = resample(&line(&[(0.0, 0.0), (10.0, 0.0)]), 2.5);
    let xs: Vec<f32> = ink.strokes[0].points.iter().map(|p| p.x).collect();
    assert_eq!(xs, vec![0.0, 2.5, 5.0, 7.5, 10.0]);
}

#[test]
fn resample_carries_distance_across_segments() {
    let ink = resample(&line(&[(0.0, 0.0), (3.0, 0.0), (3.0, 4.0)]), 2.0);
    let points = &ink.strokes[0].points;
    for pair in points.windows(2).take(points.len() - 2) {
        let d = (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y);
        assert!(d <= 2.0 + 1e-5, "{d}");
    }
    assert_eq!(*points.last().unwrap(), Point::new(3.0, 4.0));
}

#[test]
fn resample_interpolates_time() {
    let mut ink = line(&[(0.0, 0.0), (4.0, 0.0)]);
    ink.strokes[0].points[0].t = Some(0.0);
    ink.strokes[0].points[1].t = Some(40.0);
    let out = resample(&ink, 1.0);
    assert_eq!(out.strokes[0].points[2].t, Some(20.0));
}

#[test]
fn normalize_height_maps_to_unit_height() {
    let ink = normalize_height(&line(&[(10.0, 5.0), (14.0, 9.0)]));
    let (min_x, min_y, max_x, max_y) = ink.bounds().unwrap();
    assert_eq!((min_x, min_y, max_x, max_y), (0.0, 0.0, 1.0, 1.0));
}

#[test]
fn empty_ink_is_left_alone() {
    let ink = Ink::default();
    assert_eq!(normalize_height(&ink), ink);
    assert_eq!(resample(&ink, 1.0), ink);
}
