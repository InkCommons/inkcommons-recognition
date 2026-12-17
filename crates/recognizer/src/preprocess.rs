//! Line features shared by recognition and Julia training via the Rust cdylib.

use crate::{Ink, Point, Stroke};

/// Change when feature semantics or defaults change.
pub const FEATURES_VERSION: u32 = 1;

/// Prevent tiny steps or extreme aspect ratios from exhausting memory on one line.
const MAX_ROWS: usize = 1_000_000;

/// Record the complete configuration with the model. Slopes use screen coordinates
/// (positive y down). Zero disables the corresponding correction.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct FeatureConfig {
    pub version: u32,
    /// Arc length in units of corrected line height.
    pub step: f32,
    /// Baseline rise in y per unit x. Subtracted before correcting slant.
    pub baseline: f32,
    /// Stem displacement in x per unit of corrected y.
    pub slant: f32,
}

impl Default for FeatureConfig {
    fn default() -> Self {
        Self {
            version: FEATURES_VERSION,
            step: 0.05,
            baseline: 0.0,
            slant: 0.0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Features {
    /// [Δx, Δy, stroke_start] in writing order.
    pub rows: Vec<[f32; 3]>,
    /// Zero-based [stroke, point] in the original ink, one per row.
    pub index_map: Vec<[u32; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureError {
    UnsupportedVersion,
    InvalidConfig,
    NonFinitePoint,
    TooLarge,
}

impl std::fmt::Display for FeatureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::UnsupportedVersion => "unsupported feature version",
            Self::InvalidConfig => "expected finite slopes and a positive finite step",
            Self::NonFinitePoint => "expected finite point coordinates",
            Self::TooLarge => "line exceeds feature or source index limits",
        })
    }
}

impl std::error::Error for FeatureError {}

impl FeatureConfig {
    pub(crate) fn validate(self) -> Result<(), FeatureError> {
        if self.version != FEATURES_VERSION {
            return Err(FeatureError::UnsupportedVersion);
        }
        if !self.step.is_finite()
            || self.step <= 0.0
            || !self.baseline.is_finite()
            || !self.slant.is_finite()
        {
            return Err(FeatureError::InvalidConfig);
        }
        Ok(())
    }
}

/// Process a complete line without modifying its traces. Empty strokes emit no
/// rows but retain their ordinals. Only the first displacement is zeroed, so a
/// new stroke encodes the pen lift without interpolating across it.
///
/// Interpolated samples map to the nearer segment endpoint (earlier on ties).
/// Reject lines above one million rows or outside the range of source indices.
pub fn preprocess(ink: &Ink, config: FeatureConfig) -> Result<Features, FeatureError> {
    preprocess_bounded(ink, config, MAX_ROWS)
}

pub(crate) fn preprocess_bounded(
    ink: &Ink,
    config: FeatureConfig,
    limit: usize,
) -> Result<Features, FeatureError> {
    config.validate()?;
    if ink.strokes.len() > u32::MAX as usize
        || ink
            .strokes
            .iter()
            .any(|s| s.points.len() > u32::MAX as usize)
    {
        return Err(FeatureError::TooLarge);
    }
    if ink
        .strokes
        .iter()
        .flat_map(|s| &s.points)
        .any(|p| !p.x.is_finite() || !p.y.is_finite())
    {
        return Err(FeatureError::NonFinitePoint);
    }

    let line = normalize(ink, config.baseline, config.slant);
    let mut out = Features::default();
    let mut previous = None;
    for (stroke, s) in line.strokes.iter().enumerate() {
        let mut start = true;
        sample_stroke(&s.points, config.step, |p, point| {
            let last = previous.unwrap_or(p);
            let (dx, dy) = (p.x - last.x, p.y - last.y);
            if out.rows.len() == limit || !dx.is_finite() || !dy.is_finite() {
                return Err(FeatureError::TooLarge);
            }
            out.rows.push([dx, dy, if start { 1.0 } else { 0.0 }]);
            out.index_map.push([stroke as u32, point as u32]);
            previous = Some(p);
            start = false;
            Ok(())
        })?;
    }
    Ok(out)
}

/// Move the bounding box to the origin and scale to unit height. For flat ink
/// use unit width instead. Coincident points move to the origin.
pub fn normalize_height(ink: &Ink) -> Ink {
    normalize(ink, 0.0, 0.0)
}

fn normalize(ink: &Ink, baseline: f32, slant: f32) -> Ink {
    let mut out = ink.clone();
    let Some(origin) = ink.strokes.iter().find_map(|s| s.points.first()) else {
        return out;
    };
    // Centre before shearing. Use f64 so even opposite f32 extremes can be subtracted.
    let corrected = |p: &Point| {
        let x = f64::from(p.x) - f64::from(origin.x);
        let y = f64::from(p.y) - f64::from(origin.y) - f64::from(baseline) * x;
        (x - f64::from(slant) * y, y)
    };
    let (mut left, mut top, mut right, mut bottom) = (0_f64, 0_f64, 0_f64, 0_f64);
    for p in ink.strokes.iter().flat_map(|s| &s.points) {
        let (x, y) = corrected(p);
        left = left.min(x);
        top = top.min(y);
        right = right.max(x);
        bottom = bottom.max(y);
    }
    let scale = if bottom > top {
        bottom - top
    } else if right > left {
        right - left
    } else {
        1.0
    };
    for p in out.strokes.iter_mut().flat_map(|s| &mut s.points) {
        let (x, y) = corrected(p);
        p.x = ((x - left) / scale) as f32;
        p.y = ((y - top) / scale) as f32;
    }
    out
}

/// Resample every stroke at a constant distance `step` along its path.
///
/// The first and last points of each stroke are kept. Time and pressure are
/// interpolated linearly when both neighbours have them.
///
/// # Panics
/// Panics for invalid steps, non-finite path lengths or strokes longer than
/// one million steps. Use [`preprocess`] for fallible line feature extraction.
pub fn resample(ink: &Ink, step: f32) -> Ink {
    assert!(
        step.is_finite() && step > 0.0,
        "step must be finite and positive"
    );
    let mut out = Ink::default();
    for stroke in &ink.strokes {
        let mut sampled = Stroke::default();
        sample_stroke(&stroke.points, step, |p, _| {
            sampled.points.push(p);
            Ok(())
        })
        .expect("stroke too large to resample");
        // A stationary pen can still record changes in time or pressure.
        if sampled.points.len() == 1 && stroke.points.first() != stroke.points.last() {
            sampled.points.push(stroke.points[stroke.points.len() - 1]);
        }
        out.strokes.push(sampled);
    }
    out
}

fn sample_stroke(
    points: &[Point],
    step: f32,
    mut emit: impl FnMut(Point, usize) -> Result<(), FeatureError>,
) -> Result<(), FeatureError> {
    let Some(&first) = points.first() else {
        return Ok(());
    };
    emit(first, 0)?;
    let Some(last_segment) = points
        .windows(2)
        .rposition(|pair| pair[0].x != pair[1].x || pair[0].y != pair[1].y)
    else {
        return Ok(());
    };
    let step = f64::from(step);
    let mut distance = 0.0;
    let mut sample = 1;
    for (i, pair) in points.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let dx = f64::from(b.x) - f64::from(a.x);
        let dy = f64::from(b.y) - f64::from(a.y);
        let length = dx.hypot(dy);
        if length == 0.0 {
            continue;
        }
        let end = distance + length;
        if !end.is_finite() || end / step > MAX_ROWS as f64 {
            return Err(FeatureError::TooLarge);
        }
        // Count steps from the stroke start to avoid accumulating f32 error.
        // Leave exact vertices for the next segment or the explicit endpoint.
        while (sample as f64) * step < end {
            // A rounded step (e.g. 0.01) can land just short of an exact multiple.
            if i == last_segment && ((sample as f64) * step) as f32 == end as f32 {
                break;
            }
            let f = (((sample as f64) * step - distance) / length) as f32;
            emit(lerp(a, b, f), if f <= 0.5 { i } else { i + 1 })?;
            sample += 1;
        }
        distance = end;
    }
    let last = points.len() - 1;
    emit(points[last], last)
}

fn lerp(a: Point, b: Point, f: f32) -> Point {
    if f == 0.0 {
        return a;
    }
    if f == 1.0 {
        return b;
    }
    let mix = |u: Option<f32>, v: Option<f32>| Some(u? + (v? - u?) * f);
    Point {
        x: a.x + (b.x - a.x) * f,
        y: a.y + (b.y - a.y) * f,
        t: mix(a.t, b.t),
        pressure: mix(a.pressure, b.pressure),
    }
}
