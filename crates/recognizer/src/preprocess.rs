//! Preprocessing shared by training and inference.
//!
//! Training in Python must call this code through a binding instead of
//! reimplementing it, so that both sides see identical inputs.

use crate::{Ink, Point, Stroke};

/// Resample every stroke at a constant distance `step` along its path.
///
/// The first and last points of each stroke are kept. Time and pressure are
/// interpolated linearly when both neighbours have them.
pub fn resample(ink: &Ink, step: f32) -> Ink {
    assert!(step > 0.0, "step must be positive");
    Ink {
        strokes: ink
            .strokes
            .iter()
            .map(|stroke| resample_stroke(stroke, step))
            .collect(),
    }
}

fn resample_stroke(stroke: &Stroke, step: f32) -> Stroke {
    let points = &stroke.points;
    let Some(&first) = points.first() else {
        return Stroke::default();
    };
    let mut out = vec![first];
    let mut carried = 0.0;
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let length = (b.x - a.x).hypot(b.y - a.y);
        if length == 0.0 {
            continue;
        }
        let mut along = step - carried;
        while along <= length {
            out.push(lerp(a, b, along / length));
            along += step;
        }
        carried = length - (along - step);
    }
    let last = *points.last().expect("non-empty");
    if out.last() != Some(&last) {
        out.push(last);
    }
    Stroke { points: out }
}

fn lerp(a: Point, b: Point, f: f32) -> Point {
    let mix = |u: Option<f32>, v: Option<f32>| Some(u? + (v? - u?) * f);
    Point {
        x: a.x + (b.x - a.x) * f,
        y: a.y + (b.y - a.y) * f,
        t: mix(a.t, b.t),
        pressure: mix(a.pressure, b.pressure),
    }
}

/// Translate and scale the ink so that its height is 1 and it starts at x = 0, y = 0.
///
/// Returns the ink unchanged when it is empty or has no height.
pub fn normalize_height(ink: &Ink) -> Ink {
    let Some((min_x, min_y, _, max_y)) = ink.bounds() else {
        return ink.clone();
    };
    let height = max_y - min_y;
    if height <= f32::EPSILON {
        return ink.clone();
    }
    let mut out = ink.clone();
    for p in out.strokes.iter_mut().flat_map(|s| s.points.iter_mut()) {
        p.x = (p.x - min_x) / height;
        p.y = (p.y - min_y) / height;
    }
    out
}
