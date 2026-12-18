//! Fixed-size features of an isolated maths symbol, shared by training
//! (`inkrec math-symbols`) and recognition.
//!
//! Version 1, [`SYMBOL_FEATURES`] values:
//! - the symbol's strokes, in the given order, are centred on their bounding
//!   box and divided by its longer side, so that they fit in [-0.5, 0.5]
//!   with their aspect ratio kept;
//! - [`SYMBOL_POINTS`] points are spread over the strokes: one per stroke,
//!   the rest by drawn length (largest remainders, ties to the earlier
//!   stroke). Each stroke's points are equally spaced along it, from its
//!   first to its last point;
//! - each point gives `x`, `y` and 1 if it starts a stroke, else 0;
//! - then the height share `h / (w + h)` (0.5 for a dot) and the stroke
//!   count divided by 4.
//!
//! The features see no context, so they cannot tell symbols that differ only
//! by size or position, such as `.` and `\cdot`.

use crate::{Ink, Point};

pub const SYMBOL_FEATURES_VERSION: u32 = 1;
/// Points sampled per symbol.
pub const SYMBOL_POINTS: usize = 32;
/// Values per symbol.
pub const SYMBOL_FEATURES: usize = 3 * SYMBOL_POINTS + 2;
/// Most strokes a symbol may have: each needs a point.
pub const SYMBOL_MAX_STROKES: usize = SYMBOL_POINTS / 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SymbolFeatureError {
    NoStrokes,
    UnknownStroke(u32),
    EmptyStroke(u32),
    TooManyStrokes(usize),
    NonFinite,
}

impl core::fmt::Display for SymbolFeatureError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NoStrokes => f.write_str("a symbol needs at least one stroke"),
            Self::UnknownStroke(s) => write!(f, "stroke {s} is not in the ink"),
            Self::EmptyStroke(s) => write!(f, "stroke {s} has no point"),
            Self::TooManyStrokes(n) => {
                write!(f, "{n} strokes, at most {SYMBOL_MAX_STROKES} per symbol")
            }
            Self::NonFinite => f.write_str("coordinates must be finite"),
        }
    }
}

impl std::error::Error for SymbolFeatureError {}

pub(crate) fn length(points: &[Point]) -> f32 {
    points
        .windows(2)
        .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
        .sum()
}

/// Points per stroke: one each, the rest by length.
fn allocation(lengths: &[f32]) -> Vec<usize> {
    let mut counts = vec![1; lengths.len()];
    let spare = SYMBOL_POINTS - lengths.len();
    let total: f32 = lengths.iter().sum();
    let shares: Vec<f32> = if total > 0. {
        lengths.iter().map(|l| l / total * spare as f32).collect()
    } else {
        vec![spare as f32 / lengths.len() as f32; lengths.len()]
    };
    let mut given = 0;
    for (count, share) in counts.iter_mut().zip(&shares) {
        let whole = share.floor() as usize;
        *count += whole;
        given += whole;
    }
    let mut order: Vec<usize> = (0..lengths.len()).collect();
    // Stable sort: ties keep the earlier stroke first.
    order.sort_by(|&a, &b| {
        let (ra, rb) = (shares[a] - shares[a].floor(), shares[b] - shares[b].floor());
        rb.total_cmp(&ra)
    });
    for &i in order.iter().cycle().take(spare - given) {
        counts[i] += 1;
    }
    counts
}

/// `count` points equally spaced along `points` by arc length.
pub(crate) fn sample(points: &[Point], count: usize, out: &mut Vec<(f32, f32)>) {
    let total = length(points);
    let mut segment = 0;
    let mut start = 0.;
    for k in 0..count {
        let target = if count == 1 {
            0.
        } else {
            total * k as f32 / (count - 1) as f32
        };
        while segment + 1 < points.len() {
            let (a, b) = (&points[segment], &points[segment + 1]);
            let step = (b.x - a.x).hypot(b.y - a.y);
            if start + step >= target && step > 0. {
                let u = ((target - start) / step).clamp(0., 1.);
                out.push((a.x + u * (b.x - a.x), a.y + u * (b.y - a.y)));
                break;
            }
            start += step;
            segment += 1;
        }
        if segment + 1 >= points.len() {
            let last = points.last().expect("non-empty stroke");
            out.push((last.x, last.y));
        }
    }
}

/// Features of the symbol made of `strokes` of `ink`, in that order.
pub fn symbol_features(
    ink: &Ink,
    strokes: &[u32],
) -> Result<[f32; SYMBOL_FEATURES], SymbolFeatureError> {
    if strokes.is_empty() {
        return Err(SymbolFeatureError::NoStrokes);
    }
    if strokes.len() > SYMBOL_MAX_STROKES {
        return Err(SymbolFeatureError::TooManyStrokes(strokes.len()));
    }
    let mut parts = Vec::with_capacity(strokes.len());
    for &s in strokes {
        let stroke = ink
            .strokes
            .get(s as usize)
            .ok_or(SymbolFeatureError::UnknownStroke(s))?;
        if stroke.points.is_empty() {
            return Err(SymbolFeatureError::EmptyStroke(s));
        }
        if stroke
            .points
            .iter()
            .any(|p| !p.x.is_finite() || !p.y.is_finite())
        {
            return Err(SymbolFeatureError::NonFinite);
        }
        parts.push(stroke.points.as_slice());
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in parts.iter().flat_map(|s| s.iter()) {
        (x0, y0, x1, y1) = (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y));
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let scale = w.max(h);
    let scale = if scale > 0. { scale } else { 1. };
    let (cx, cy) = ((x0 + x1) / 2., (y0 + y1) / 2.);
    let lengths: Vec<f32> = parts.iter().map(|s| length(s)).collect();
    let mut out = [0f32; SYMBOL_FEATURES];
    let mut k = 0;
    for (part, count) in parts.iter().zip(allocation(&lengths)) {
        let mut points = Vec::with_capacity(count);
        sample(part, count, &mut points);
        for (j, (x, y)) in points.into_iter().enumerate() {
            out[3 * k] = (x - cx) / scale;
            out[3 * k + 1] = (y - cy) / scale;
            out[3 * k + 2] = f32::from(u8::from(j == 0));
            k += 1;
        }
    }
    debug_assert_eq!(k, SYMBOL_POINTS);
    out[3 * SYMBOL_POINTS] = if w + h > 0. { h / (w + h) } else { 0.5 };
    out[3 * SYMBOL_POINTS + 1] = strokes.len() as f32 / 4.;
    if out.iter().any(|v| !v.is_finite()) {
        return Err(SymbolFeatureError::NonFinite);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Stroke;

    fn stroke(points: &[(f32, f32)]) -> Stroke {
        Stroke {
            points: points
                .iter()
                .map(|&(x, y)| Point {
                    x,
                    y,
                    t: None,
                    pressure: None,
                })
                .collect(),
        }
    }

    #[test]
    fn a_plus_sign_splits_points_by_length() {
        // Vertical stroke 4 long, horizontal stroke 2 long.
        let ink = Ink {
            strokes: vec![
                stroke(&[(0., -2.), (0., 2.)]),
                stroke(&[(-1., 0.), (1., 0.)]),
            ],
        };
        let f = symbol_features(&ink, &[0, 1]).unwrap();
        // 1 + 1 points, then 30 spare: 20 and 10. So 21 and 11.
        let starts: Vec<usize> = (0..SYMBOL_POINTS).filter(|&k| f[3 * k + 2] == 1.).collect();
        assert_eq!(starts, [0, 21]);
        // Box 2 wide and 4 high, scaled by 4, centred on 0.
        assert_eq!((f[0], f[1]), (0., -0.5));
        assert_eq!((f[3 * 20], f[3 * 20 + 1]), (0., 0.5));
        assert_eq!((f[3 * 21], f[3 * 21 + 1]), (-0.25, 0.));
        assert_eq!((f[3 * 31], f[3 * 31 + 1]), (0.25, 0.));
        assert_eq!(f[3 * SYMBOL_POINTS], 4. / 6.);
        assert_eq!(f[3 * SYMBOL_POINTS + 1], 0.5);
    }

    #[test]
    fn features_ignore_position_and_scale() {
        let a = Ink {
            strokes: vec![stroke(&[(0., 0.), (3., 1.), (1., 4.)])],
        };
        let b = Ink {
            strokes: vec![stroke(&[(10., 20.), (16., 22.), (12., 28.)])],
        };
        let (fa, fb) = (
            symbol_features(&a, &[0]).unwrap(),
            symbol_features(&b, &[0]).unwrap(),
        );
        for (x, y) in fa.iter().zip(&fb) {
            assert!((x - y).abs() < 1e-6);
        }
    }

    #[test]
    fn a_dot_is_centred() {
        let ink = Ink {
            strokes: vec![stroke(&[(5., 5.)])],
        };
        let f = symbol_features(&ink, &[0]).unwrap();
        assert!(f[..3 * SYMBOL_POINTS]
            .chunks(3)
            .enumerate()
            .all(|(k, p)| p == [0., 0., f32::from(u8::from(k == 0))]));
        assert_eq!(f[3 * SYMBOL_POINTS], 0.5);
    }

    #[test]
    fn invalid_symbols_are_rejected() {
        let ink = Ink {
            strokes: vec![stroke(&[]), stroke(&[(f32::NAN, 0.)])],
        };
        assert_eq!(
            symbol_features(&ink, &[]),
            Err(SymbolFeatureError::NoStrokes)
        );
        assert_eq!(
            symbol_features(&ink, &[2]),
            Err(SymbolFeatureError::UnknownStroke(2))
        );
        assert_eq!(
            symbol_features(&ink, &[0]),
            Err(SymbolFeatureError::EmptyStroke(0))
        );
        assert_eq!(
            symbol_features(&ink, &[1]),
            Err(SymbolFeatureError::NonFinite)
        );
        let many: Vec<u32> = vec![1; SYMBOL_MAX_STROKES + 1];
        assert_eq!(
            symbol_features(&ink, &many),
            Err(SymbolFeatureError::TooManyStrokes(SYMBOL_MAX_STROKES + 1))
        );
    }
}
