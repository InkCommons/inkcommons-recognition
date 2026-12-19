//! Line features shared by recognition and Julia training via the Rust cdylib.

use crate::{Ink, Point, Stroke};

/// Default feature version. Change when feature semantics or defaults change.
pub const FEATURES_VERSION: u32 = 1;

/// Version 2 ([ADR 0035](../../../docs/adr/0035-start-offset-features.md)):
/// version 1 with the first row set to the pen's approach to the first point
/// from [START_ORIGIN] instead of zero. Every later stroke start already
/// carries the jump from the previous point, so the first character is no
/// longer the only one read without where it starts.
pub const FEATURES_VERSION_START: u32 = 2;

/// Virtual pen position before the first point, in normalised line units:
/// a quarter of the line height left of the line box, at its bottom (y is
/// added to the bottom of the resampled line).
pub const START_ORIGIN: [f32; 2] = [-0.25, 0.0];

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
        if self.version != FEATURES_VERSION && self.version != FEATURES_VERSION_START {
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
/// rows but retain their ordinals. A new stroke encodes the pen lift as the
/// jump from the previous point, without interpolating across it. In version
/// 1 the first displacement is zero. In version 2 it is the approach from
/// [START_ORIGIN], with y measured from the bottom of the normalised line.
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
    let mut out = Features::default();
    let mut previous = None;
    let mut first = None;
    let mut bottom = f32::MIN;
    sample_line(ink, config, |p, stroke, point, start| {
        let last = previous.unwrap_or(p);
        let (dx, dy) = (p.x - last.x, p.y - last.y);
        if out.rows.len() == limit || !dx.is_finite() || !dy.is_finite() {
            return Err(FeatureError::TooLarge);
        }
        out.rows.push([dx, dy, if start { 1.0 } else { 0.0 }]);
        out.index_map.push([stroke, point]);
        first = first.or(Some(p));
        bottom = bottom.max(p.y);
        previous = Some(p);
        Ok(())
    })?;
    if let (FEATURES_VERSION_START, Some(p), Some(row)) =
        (config.version, first, out.rows.first_mut())
    {
        row[0] = p.x - START_ORIGIN[0];
        row[1] = p.y - (bottom + START_ORIGIN[1]);
    }
    Ok(out)
}

/// The affine map from input coordinates to the normalised line, in the
/// input's own coordinates. See [Normalization::apply].
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct Normalization {
    /// First point of the line, moved to the origin before the corrections.
    pub origin: [f64; 2],
    /// Configured baseline rise in y per unit x, subtracted first.
    pub baseline: f32,
    /// Configured stem displacement in x per unit of corrected y.
    pub slant: f32,
    /// Corrected bounding box corner, moved to (0, 0).
    pub left: f64,
    pub top: f64,
    /// Corrected height (or width for flat ink) mapped to 1.
    pub scale: f64,
}

impl Normalization {
    /// Normalised coordinates of an input point, as the features see it.
    pub fn apply(&self, x: f64, y: f64) -> [f64; 2] {
        let x = x - self.origin[0];
        let y = y - self.origin[1] - f64::from(self.baseline) * x;
        let x = x - f64::from(self.slant) * y;
        [(x - self.left) / self.scale, (y - self.top) / self.scale]
    }

    /// Input coordinates of a normalised point: the inverse of [Self::apply].
    pub fn invert(&self, x: f64, y: f64) -> [f64; 2] {
        let y = y * self.scale + self.top;
        let x = x * self.scale + self.left + f64::from(self.slant) * y;
        let y = y + f64::from(self.baseline) * x;
        [x + self.origin[0], y + self.origin[1]]
    }
}

/// Resampled, normalised points in feature order, one per feature row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Samples {
    /// Normalised (x, y), as integrated by the feature deltas.
    pub points: Vec<[f32; 2]>,
    /// True where a row starts a stroke (pen down).
    pub starts: Vec<bool>,
    /// Same as [Features::index_map].
    pub index_map: Vec<[u32; 2]>,
    pub transform: Option<Normalization>,
}

/// The points behind [preprocess]: the same normalisation and resampling,
/// as absolute positions instead of deltas, with the transform used. For
/// diagnostics; recognition reads [Features] only.
pub fn samples(ink: &Ink, config: FeatureConfig) -> Result<Samples, FeatureError> {
    let mut out = Samples::default();
    out.transform = sample_line(ink, config, |p, stroke, point, start| {
        if out.points.len() == MAX_ROWS {
            return Err(FeatureError::TooLarge);
        }
        out.points.push([p.x, p.y]);
        out.starts.push(start);
        out.index_map.push([stroke, point]);
        Ok(())
    })?;
    Ok(out)
}

// Validate, normalise, then resample each stroke. Shared by the features
// and the diagnostic samples, so both see exactly the same points.
fn sample_line(
    ink: &Ink,
    config: FeatureConfig,
    mut emit: impl FnMut(Point, u32, u32, bool) -> Result<(), FeatureError>,
) -> Result<Option<Normalization>, FeatureError> {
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

    let (line, transform) = normalize(ink, config.baseline, config.slant);
    for (stroke, s) in line.strokes.iter().enumerate() {
        let mut start = true;
        sample_stroke(&s.points, config.step, |p, point| {
            emit(p, stroke as u32, point as u32, start)?;
            start = false;
            Ok(())
        })?;
    }
    Ok(transform)
}

/// Move the bounding box to the origin and scale to unit height. For flat ink
/// use unit width instead. Coincident points move to the origin.
pub fn normalize_height(ink: &Ink) -> Ink {
    normalize(ink, 0.0, 0.0).0
}

fn normalize(ink: &Ink, baseline: f32, slant: f32) -> (Ink, Option<Normalization>) {
    let mut out = ink.clone();
    let Some(origin) = ink.strokes.iter().find_map(|s| s.points.first()) else {
        return (out, None);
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
    let transform = Normalization {
        origin: [f64::from(origin.x), f64::from(origin.y)],
        baseline,
        slant,
        left,
        top,
        scale,
    };
    (out, Some(transform))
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
