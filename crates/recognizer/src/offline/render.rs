//! Render captured ink to a clean RGB8 line for the offline reader (M7.7).
//!
//! The strokes are drawn as they are, in any order, with a round pen on
//! plain paper: no ruling, scan noise or camera. Only the scale is chosen.
//! Ink units are unknown (CSS pixels, tablet units, engine units), so the
//! scale maps a robust measure of the writing's vertical extent, the
//! inter-quartile range of arc-length samples of y, to a fixed number of
//! pixels calibrated on the offline model's training renders.
use crate::Ink;

/// How to draw one line. See [RenderOptions::default].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderOptions {
    /// Target [vertical_spread] in pixels.
    pub spread_px: f32,
    /// Nominal pen width in pixels, as in the M7.3 renderer. The tip radius
    /// is half of it, the M7.3 radius at mid pressure. Pressure is ignored
    /// because devices report it on different scales.
    pub pen_width_px: f32,
}

impl Default for RenderOptions {
    /// `spread_px` is the median spread of the M7.4 training lines at their
    /// rendered scale (`inkrec render-calibrate`), so the x-height lands
    /// near the 14 px the model was trained on. The pen is the mean M7.3 pen.
    fn default() -> Self {
        Self {
            spread_px: SPREAD_PX,
            pen_width_px: 2.6,
        }
    }
}

/// Median over the 2,400 M7.4 training lines (p10 8.5, p90 13.6). See the
/// M7.7 report.
pub const SPREAD_PX: f32 = 10.8;

const LEFT: f32 = 60.;
const RIGHT: f32 = 40.;
const MARGIN_Y: f32 = 30.;
const PAPER: [f32; 3] = [249., 248., 244.];
const INK: [f32; 3] = [25., 32., 49.];

/// An upright packed RGB8 line and the map from ink to pixel coordinates:
/// `pixel = origin + scale * ink`.
#[derive(Clone, Debug, PartialEq)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
    pub scale: f32,
    pub origin: [f32; 2],
}

/// Inter-quartile range of y over points spaced evenly along the strokes,
/// in ink units. Each isolated point counts once. Returns `None` for empty
/// or non-finite ink. Scale-invariant up to sampling.
pub fn vertical_spread(ink: &Ink) -> Option<f32> {
    let (l, t, r, b) = ink.bounds()?;
    if ![l, t, r, b].iter().all(|v| v.is_finite()) {
        return None;
    }
    let step = ((r - l).hypot(b - t) / 2000.).max(f32::MIN_POSITIVE);
    let mut ys = Vec::new();
    for stroke in &ink.strokes {
        let Some(first) = stroke.points.first() else {
            continue;
        };
        ys.push(first.y);
        // Carry the distance to the next sample across segment ends.
        let mut carry = 0.;
        for w in stroke.points.windows(2) {
            let (a, b) = (w[0], w[1]);
            let length = (b.x - a.x).hypot(b.y - a.y);
            let mut d = step - carry;
            while d <= length {
                ys.push(a.y + (b.y - a.y) * d / length);
                d += step;
            }
            carry = length - (d - step);
        }
    }
    ys.sort_by(f32::total_cmp);
    let q = |p: f32| ys[((ys.len() - 1) as f32 * p).round() as usize];
    Some(q(0.75) - q(0.25))
}

/// Draw the line. The spread is at least 0.15 of the ink height, so a few
/// unusual strokes cannot blow up the scale. Flat ink (a dash) uses a quarter
/// of its width and a single dot keeps scale one. Very long lines shrink to fit the
/// 4096 by 512 limit of [super::image_features].
pub fn render_ink(ink: &Ink, options: RenderOptions) -> Result<Raster, &'static str> {
    if !(options.spread_px > 0. && options.pen_width_px > 0.)
        || !options.spread_px.is_finite()
        || !options.pen_width_px.is_finite()
    {
        return Err("expected a positive spread and pen width");
    }
    let spread = vertical_spread(ink).ok_or("expected finite, non-empty ink")?;
    let (l, t, r, b) = ink.bounds().ok_or("expected finite, non-empty ink")?;
    let (w, h) = (r - l, b - t);
    let spread = match spread.max(0.15 * h) {
        0. => 0.25 * w,
        s => s,
    };
    let mut scale = if spread > 0. {
        options.spread_px / spread
    } else {
        1.
    };
    let radius = options.pen_width_px / 2.;
    let pad = 2. * radius;
    if w > 0. {
        scale = scale.min((4096. - LEFT - RIGHT - pad) / w);
    }
    if h > 0. {
        scale = scale.min((512. - 2. * MARGIN_Y - pad) / h);
    }
    let width = (w * scale + LEFT + RIGHT).ceil() as usize;
    let height = (h * scale + 2. * MARGIN_Y).ceil() as usize;
    let origin = [LEFT - scale * l, MARGIN_Y - scale * t];
    let project = |x: f32, y: f32| [origin[0] + scale * x, origin[1] + scale * y];

    let mut mask = vec![0f32; width * height];
    for stroke in &ink.strokes {
        let mut previous = None;
        for p in &stroke.points {
            let here = project(p.x, p.y);
            capsule(
                previous.unwrap_or(here),
                here,
                radius,
                width,
                height,
                &mut mask,
            );
            previous = Some(here);
        }
    }
    let mut rgb = Vec::with_capacity(3 * mask.len());
    for alpha in mask {
        for k in 0..3 {
            rgb.push(((1. - alpha) * PAPER[k] + alpha * INK[k]).round() as u8);
        }
    }
    Ok(Raster {
        width: width as u32,
        height: height as u32,
        rgb,
        scale,
        origin,
    })
}

// A round-capped segment with a one-pixel antialias ramp, as in M7.3.
fn capsule(a: [f32; 2], b: [f32; 2], radius: f32, width: usize, height: usize, mask: &mut [f32]) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let pad = radius + 0.5;
    let x0 = (a[0].min(b[0]) - pad).floor().max(0.) as usize;
    let y0 = (a[1].min(b[1]) - pad).floor().max(0.) as usize;
    let x1 = ((a[0].max(b[0]) + pad).ceil().max(0.) as usize).min(width);
    let y1 = ((a[1].max(b[1]) + pad).ceil().max(0.) as usize).min(height);
    for j in y0..y1 {
        for i in x0..x1 {
            let (px, py) = (i as f32 + 0.5 - a[0], j as f32 + 0.5 - a[1]);
            let s = if len2 == 0. {
                0.
            } else {
                ((px * dx + py * dy) / len2).clamp(0., 1.)
            };
            let distance = (px - s * dx).hypot(py - s * dy);
            let alpha = (radius + 0.5 - distance).clamp(0., 1.);
            let pixel = &mut mask[j * width + i];
            *pixel = pixel.max(alpha);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Point, Stroke};

    fn stroke(points: &[(f32, f32)]) -> Stroke {
        Stroke {
            points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        }
    }

    #[test]
    fn spread_is_scale_invariant_and_ignores_stroke_order() {
        let a = stroke(&[(0., 0.), (10., 0.), (10., 10.), (0., 10.)]);
        let dot = stroke(&[(5., -20.)]);
        let ink = Ink {
            strokes: vec![a.clone(), dot.clone()],
        };
        let spread = vertical_spread(&ink).unwrap();
        assert!((spread - 10.).abs() < 0.1, "{spread}");
        let scaled = Ink {
            strokes: ink
                .strokes
                .iter()
                .map(|s| Stroke {
                    points: s
                        .points
                        .iter()
                        .map(|p| Point::new(3. * p.x, 3. * p.y))
                        .collect(),
                })
                .collect(),
        };
        assert!((vertical_spread(&scaled).unwrap() - 3. * spread).abs() < 0.3);
        let reordered = Ink {
            strokes: vec![dot, a],
        };
        assert_eq!(vertical_spread(&reordered), Some(spread));
        assert_eq!(vertical_spread(&Ink::default()), None);
    }

    #[test]
    fn same_pixels_in_any_stroke_order_and_fixed_scale() {
        let body = stroke(&[(0., 0.), (30., 0.), (30., 20.)]);
        let accent = stroke(&[(10., -15.), (18., -22.)]);
        let options = RenderOptions::default();
        let first = render_ink(
            &Ink {
                strokes: vec![body.clone(), accent.clone()],
            },
            options,
        )
        .unwrap();
        let second = render_ink(
            &Ink {
                strokes: vec![accent, body],
            },
            options,
        )
        .unwrap();
        assert_eq!(first, second);
        assert_eq!(first.rgb.len(), 3 * (first.width * first.height) as usize);
        // Ink at the projected start of the body, paper in the far corner.
        let [x, y] = [first.origin[0], first.origin[1]];
        let at = |x: f32, y: f32| first.rgb[3 * (y as usize * first.width as usize + x as usize)];
        assert_eq!(at(x, y), INK[0] as u8);
        assert_eq!(at(0., 0.), PAPER[0] as u8);
        let features =
            super::super::image_features(&first.rgb, first.width as usize, first.height as usize)
                .unwrap();
        assert_eq!(features.len(), (first.width as usize).div_ceil(4));
    }

    #[test]
    fn dash_and_long_lines_stay_within_feature_limits() {
        let dash = Ink {
            strokes: vec![stroke(&[(0., 0.), (1., 0.)])],
        };
        let r = render_ink(&dash, RenderOptions::default()).unwrap();
        assert!(r.width <= 4096 && r.height <= 512);
        let long = Ink {
            strokes: vec![stroke(&[(0., 0.), (1e4, 0.), (1e4, 1.), (0., 1.)])],
        };
        let r = render_ink(&long, RenderOptions::default()).unwrap();
        assert!(r.width <= 4096 && r.height <= 512);
        assert!(render_ink(&Ink::default(), RenderOptions::default()).is_err());
    }
}
