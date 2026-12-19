use inkcommons_recognizer::preprocess::{
    normalize_height, preprocess, resample, FeatureConfig, FeatureError, Features,
    FEATURES_VERSION, FEATURES_VERSION_START, START_ORIGIN,
};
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

#[test]
fn pen_lifts_keep_the_jump_and_original_ordinals() {
    let mut ink = line(&[(1., 1.), (1., 3.)]);
    ink.strokes.insert(0, Stroke::default());
    ink.strokes.push(Stroke::default());
    ink.strokes.push(Stroke {
        points: vec![Point::new(4., 2.)],
    });
    let config = FeatureConfig {
        step: 0.5,
        ..Default::default()
    };
    let out = preprocess(&ink, config).unwrap();
    assert_eq!(
        out.rows,
        [[0., 0., 1.], [0., 0.5, 0.], [0., 0.5, 0.], [1.5, -0.5, 1.]]
    );
    assert_eq!(out.index_map, [[1, 0], [1, 0], [1, 1], [3, 0]]);
}

#[test]
fn optional_shears_remove_baseline_then_slant_before_scaling() {
    let original = line(&[(0., 0.), (0., 2.), (4., 2.)]);
    let tilted = line(&[(0., 0.), (1., 2.25), (5., 3.25)]);
    let config = FeatureConfig {
        baseline: 0.25,
        slant: 0.5,
        ..Default::default()
    };
    let expected = preprocess(&original, FeatureConfig::default()).unwrap();
    assert_eq!(preprocess(&tilted, config).unwrap(), expected);
    assert_eq!(expected.rows.len(), 61);
}

#[test]
fn empty_flat_coincident_and_closed_strokes() {
    let config = FeatureConfig::default();
    assert_eq!(config.version, FEATURES_VERSION);
    for ink in [Ink::default(), line(&[])] {
        assert_eq!(preprocess(&ink, config).unwrap(), Features::default());
    }
    for n in 1..8 {
        let mut ink = line(&vec![(2., -3.); n]);
        ink.strokes[0].points[0].pressure = Some(0.5);
        let out = preprocess(&ink, config).unwrap();
        assert_eq!(out.rows, [[0., 0., 1.]]);
        assert_eq!(out.index_map, [[0, 0]]);
    }
    let flat = line(&[(1., 7.), (10., 7.)]);
    let out = preprocess(&flat, config).unwrap();
    assert_eq!(out.rows.len(), 21);
    assert!(out.rows[1..]
        .iter()
        .all(|r| (r[0] - 0.05).abs() < 1e-6 && r[1] == 0.));
    let fine = FeatureConfig {
        step: 0.01,
        ..config
    };
    assert_eq!(preprocess(&flat, fine).unwrap().rows.len(), 101);
    let looped = line(&[(0., 0.), (1., 0.), (0., 0.), (0., 0.)]);
    let coarse = FeatureConfig { step: 3., ..config };
    assert_eq!(
        preprocess(&looped, coarse).unwrap().index_map,
        [[0, 0], [0, 3]]
    );
}

#[test]
fn translated_and_scaled_lines_keep_features_and_valid_ordered_sources() {
    for width in 1..=8 {
        let w = width as f32;
        let mut ink = line(&[(-w, 0.), (0., 2.), (0., 2.), (w, -1.), (w, 3.)]);
        ink.strokes[0].points[2].t = Some(23.);
        ink.strokes.push(Stroke::default());
        ink.strokes.push(Stroke {
            points: vec![Point::new(0., -2.), Point::new(w, -2.)],
        });
        let saved = ink.clone();
        for step in [0.05, 0.25, 1., 5.] {
            let config = FeatureConfig {
                step,
                ..Default::default()
            };
            let out = preprocess(&ink, config).unwrap();
            assert_eq!(out.rows.len(), out.index_map.len());
            assert!(out.index_map.windows(2).all(|pair| pair[0] <= pair[1]));
            for (row, &[s, p]) in out.rows.iter().zip(&out.index_map) {
                assert!(row.iter().all(|v| v.is_finite()));
                assert!((p as usize) < ink.strokes[s as usize].points.len());
            }
            for (scale, dx, dy) in [(0.25, -5., 11.), (3., 12., -3.), (1e-10, 0., 0.)] {
                let mut other = ink.clone();
                for p in other.strokes.iter_mut().flat_map(|s| &mut s.points) {
                    p.x = p.x * scale + dx;
                    p.y = p.y * scale + dy;
                }
                let actual = preprocess(&other, config).unwrap();
                assert_eq!(actual.index_map, out.index_map);
                for (a, b) in actual.rows.iter().flatten().zip(out.rows.iter().flatten()) {
                    assert!((a - b).abs() < 1e-5);
                }
            }
        }
        assert_eq!(ink, saved);
    }
}

#[test]
fn invalid_or_unbounded_requests_fail() {
    let ink = line(&[(0., 0.), (1., 1.)]);
    let config = FeatureConfig::default();
    assert_eq!(
        preprocess(
            &ink,
            FeatureConfig {
                version: 0,
                ..config
            }
        ),
        Err(FeatureError::UnsupportedVersion)
    );
    for step in [0., -1., f32::NAN, f32::INFINITY] {
        assert_eq!(
            preprocess(&ink, FeatureConfig { step, ..config }),
            Err(FeatureError::InvalidConfig)
        );
    }
    assert_eq!(
        preprocess(
            &ink,
            FeatureConfig {
                step: f32::MIN_POSITIVE,
                ..config
            }
        ),
        Err(FeatureError::TooLarge)
    );
    assert_eq!(
        preprocess(&line(&[(0., f32::NAN)]), config),
        Err(FeatureError::NonFinitePoint)
    );
}

#[test]
fn version_two_starts_from_the_virtual_origin() {
    // Two strokes: a stroke from mid-height to the top, then one at the bottom.
    let ink = Ink {
        strokes: vec![
            Stroke {
                points: vec![Point::new(1., 1.), Point::new(1., 0.)],
            },
            Stroke {
                points: vec![Point::new(2., 2.), Point::new(3., 2.)],
            },
        ],
    };
    let v1 = FeatureConfig {
        step: 0.25,
        ..Default::default()
    };
    let v2 = FeatureConfig {
        version: FEATURES_VERSION_START,
        ..v1
    };
    let (a, b) = (preprocess(&ink, v1).unwrap(), preprocess(&ink, v2).unwrap());
    assert_eq!(a.index_map, b.index_map);
    assert_eq!(a.rows[1..], b.rows[1..]);
    assert_eq!(a.rows[0], [0., 0., 1.]);
    // Normalised line: height 2 maps to 1, the box starts at x = 1, so the
    // first point is (0, 0.5) and the bottom of the line is y = 1.
    let [x, y, start] = b.rows[0];
    assert_eq!(start, 1.);
    assert!((x - (0. - START_ORIGIN[0])).abs() < 1e-6);
    assert!((y - (0.5 - 1.)).abs() < 1e-6);
    assert_eq!(
        preprocess(&ink, FeatureConfig { version: 3, ..v1 }),
        Err(FeatureError::UnsupportedVersion)
    );
    // An empty line has no first row in either version.
    assert_eq!(
        preprocess(&Ink::default(), v2).unwrap(),
        Features::default()
    );
}
