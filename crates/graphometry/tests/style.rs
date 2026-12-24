// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Style measurements on synthetic Cursive lines only.
use inkcommons_cursive::{
    layout_school_with_options, CursiveOptions, FrenchHand, FrenchStyle, PenPoint,
};
use inkcommons_graphometry::style::{measure_line, AlignedLine, LineStyle, StyleError};
use inkcommons_recognizer::{Ink, Point, Stroke};

const TEXT: &str = "le chat boit du lait dans la cuisine";

fn layout(pen: CursiveOptions, lift: bool) -> Vec<PenPoint> {
    let mut features = FrenchHand::Traditionnelle.school_features().unwrap();
    features.lift_before_rounds = lift;
    layout_school_with_options(TEXT, 7, &pen, &FrenchStyle::default(), &features).unwrap()
}

fn pen(slant: f64, width: f64) -> CursiveOptions {
    CursiveOptions {
        slant,
        width,
        variation: 0.0,
        ..CursiveOptions::default()
    }
}

fn measure(points: &[PenPoint], scale: f64, times: bool) -> LineStyle {
    let (mut ink, mut letters) = (Ink::default(), Vec::<Vec<u32>>::new());
    for p in points {
        if p.pen_down == 0 || ink.strokes.is_empty() {
            ink.strokes.push(Stroke { points: Vec::new() });
            letters.push(Vec::new());
        }
        ink.strokes.last_mut().unwrap().points.push(Point {
            x: (p.x * scale) as f32,
            y: (p.y * scale) as f32,
            t: times.then_some(p.time_ms as f32),
            pressure: None,
        });
        letters.last_mut().unwrap().push(p.letter);
    }
    measure_line(&AlignedLine {
        ink: &ink,
        letters: &letters,
        text: TEXT,
    })
    .unwrap()
}

#[test]
fn slant_follows_the_engine_shear() {
    for slant in [-0.1, 0.0, 0.2, 0.4] {
        let measured = measure(&layout(pen(slant, 1.0), false), 1.0, true)
            .slant
            .unwrap();
        assert!((measured - slant).abs() < 0.03, "{slant}: {measured}");
    }
}

#[test]
fn ratios_do_not_depend_on_the_coordinate_unit() {
    let points = layout(pen(0.2, 1.0), false);
    let (a, b) = (measure(&points, 1.0, true), measure(&points, 37.5, true));
    assert!((b.x_height.unwrap() / a.x_height.unwrap() - 37.5).abs() < 1e-3);
    for ((name, x), (_, y)) in a.fields().into_iter().zip(b.fields()).skip(1) {
        assert_eq!(x.is_some(), y.is_some(), "{name}");
        let (Some(x), Some(y)) = (x, y) else { continue };
        assert!((x - y).abs() <= 1e-3 * x.abs().max(1.0), "{name}: {x} {y}");
    }
}

#[test]
fn wider_pen_gives_wider_letters_and_lifts_break_joins() {
    let narrow = measure(&layout(pen(0.2, 0.8), false), 1.0, true);
    let wide = measure(&layout(pen(0.2, 1.3), false), 1.0, true);
    assert!(wide.letter_width.unwrap() > narrow.letter_width.unwrap() * 1.3);
    let lifted = measure(&layout(pen(0.2, 1.0), true), 1.0, true);
    assert_eq!(narrow.lift_before_round, Some(0.0));
    assert_eq!(lifted.lift_before_round, Some(1.0));
    assert!(lifted.connection_rate.unwrap() < narrow.connection_rate.unwrap());
    assert!(lifted.strokes_per_word.unwrap() > narrow.strokes_per_word.unwrap());
}

#[test]
fn kinematics_need_a_time_channel() {
    let style = measure(&layout(pen(0.2, 1.0), false), 1.0, false);
    assert!(style.x_height.is_some());
    assert_eq!((style.speed, style.pause_ms), (None, None));
}

#[test]
fn misaligned_input_is_refused() {
    let ink = Ink {
        strokes: vec![Stroke {
            points: vec![Point {
                x: 0.0,
                y: 0.0,
                t: None,
                pressure: None,
            }],
        }],
    };
    let line = |letters: &[Vec<u32>]| {
        measure_line(&AlignedLine {
            ink: &ink,
            letters,
            text: "ab",
        })
    };
    assert_eq!(line(&[]), Err(StyleError::AlignmentShape));
    assert_eq!(line(&[vec![5]]), Err(StyleError::IndexOutOfText));
    assert_eq!(line(&[vec![0]]).unwrap().x_height, None);
}
