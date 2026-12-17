use crate::Result;
use inkcommons_inkml::{profile::Profile, Document};
use serde::Serialize;

type XY = [f64; 2];
type Rect = [usize; 4];

/// A planar camera centred on the sheet. The paper sampler uses the inverse
/// of the same map used by strokes, baselines and line corners.
#[derive(Serialize)]
pub struct View {
    centre: XY,
    sin: f64,
    cos: f64,
    tilt: XY,
    offset: XY,
    pub width: usize,
    pub height: usize,
}

impl View {
    pub fn new([w, h]: XY, degrees: f64, perspective: XY) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let mut view = Self {
            centre: [w / 2., h / 2.],
            sin,
            cos,
            tilt: perspective.map(|v| v / w.max(h)),
            offset: [0.; 2],
            width: 0,
            height: 0,
        };
        // A homography maps edges to straight lines. Fitting the four
        // corners suffices because the sampled divisor stays positive.
        let mut lo = [0_f64; 2];
        let mut hi = [0_f64; 2];
        for corner in [[0., 0.], [w, 0.], [0., h], [w, h]] {
            let p = view.project(corner);
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        view.offset = lo.map(|v| -v);
        view.width = (hi[0] - lo[0]).ceil() as usize;
        view.height = (hi[1] - lo[1]).ceil() as usize;
        view
    }

    pub fn project(&self, [x, y]: XY) -> XY {
        let (x, y) = (x - self.centre[0], y - self.centre[1]);
        let d = 1. + self.tilt[0] * x + self.tilt[1] * y;
        [
            self.offset[0] + (self.cos * x - self.sin * y) / d,
            self.offset[1] + (self.sin * x + self.cos * y) / d,
        ]
    }

    pub fn inverse(&self, [u, v]: XY) -> XY {
        let (u, v) = (u - self.offset[0], v - self.offset[1]);
        let (x, y) = (self.cos * u + self.sin * v, self.cos * v - self.sin * u);
        let d = 1. - self.tilt[0] * x - self.tilt[1] * y;
        [self.centre[0] + x / d, self.centre[1] + y / d]
    }
}

#[derive(Clone, Copy)]
struct Tip {
    xy: XY,
    radius: f64,
    owner: usize,
}

pub fn draw(
    doc: &Document,
    ann: &Profile,
    truth: &str,
    project: impl Fn(f32, f32) -> XY,
    view: &View,
    pen_width: f64,
    mask: &mut [u8],
) -> Result<Vec<Option<Rect>>> {
    let mut boxes = vec![None; truth.chars().count()];
    let mut strokes: Vec<Vec<_>> = doc
        .ink
        .strokes
        .iter()
        .map(|s| {
            s.points
                .iter()
                .map(|p| Tip {
                    xy: project(p.x, p.y),
                    radius: pen_width * (0.25 + 0.5 * f64::from(p.pressure.unwrap_or(0.5))),
                    owner: usize::MAX,
                })
                .collect()
        })
        .collect();
    for span in &ann.truth_spans {
        if span.chars.len() != 1 {
            return Err("expected single-scalar engine spans".into());
        }
        for r in &span.ink {
            for tip in &mut strokes[r.stroke as usize][r.start as usize..r.end as usize] {
                if tip.owner != usize::MAX {
                    return Err("overlapping engine spans".into());
                }
                tip.owner = span.chars.start as usize;
            }
        }
    }
    for stroke in strokes {
        let mut previous = None;
        for tip in stroke {
            if tip.owner == usize::MAX {
                return Err("unlabelled ink point".into());
            }
            // Also paint the first sample, including isolated dots.
            segment(previous.unwrap_or(tip), tip, view, mask, &mut boxes);
            previous = Some(tip);
        }
    }
    if truth
        .chars()
        .zip(&boxes)
        .any(|(c, b)| !c.is_whitespace() && b.is_none())
    {
        return Err(format!("missing character region in {truth:?}").into());
    }
    Ok(boxes)
}

// Round caps and a one-pixel antialias ramp. Split a join between labels
// at its midpoint. Each label keeps its own support even under overdraw.
fn segment(a: Tip, b: Tip, view: &View, mask: &mut [u8], boxes: &mut [Option<Rect>]) {
    let [x, y] = a.xy;
    let [u, v] = b.xy;
    let (dx, dy) = (u - x, v - y);
    let len2 = dx * dx + dy * dy;
    let pad = a.radius.max(b.radius) + 0.5;
    let right = view.width.min((x.max(u) + pad).ceil() as usize);
    let bottom = view.height.min((y.max(v) + pad).ceil() as usize);
    for j in (y.min(v) - pad) as usize..bottom {
        for i in (x.min(u) - pad) as usize..right {
            let (px, py) = (i as f64 + 0.5 - x, j as f64 + 0.5 - y);
            let t = if len2 == 0. {
                1.
            } else {
                ((px * dx + py * dy) / len2).clamp(0., 1.)
            };
            let distance = ((px - t * dx).powi(2) + (py - t * dy).powi(2)).sqrt();
            let radius = a.radius + t * (b.radius - a.radius);
            let alpha = ((radius + 0.5 - distance) * 255.).round() as u8;
            if alpha == 0 {
                continue;
            }
            let pixel = &mut mask[j * view.width + i];
            *pixel = (*pixel).max(alpha);
            let owner = if t < 0.5 { a.owner } else { b.owner };
            let rect = boxes[owner].get_or_insert([i, j, i + 1, j + 1]);
            rect[0] = rect[0].min(i);
            rect[1] = rect[1].min(j);
            rect[2] = rect[2].max(i + 1);
            rect[3] = rect[3].max(j + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkcommons_cursive::{export_inkml, PenPoint};

    #[test]
    fn projected_join_delayed_dot_and_lifts_follow_scalar_spans() {
        let point = |x, y, letter, pen_down, pressure| PenPoint {
            x,
            y,
            letter,
            pen_down,
            pressure,
            time_ms: 0.,
        };
        let points = [
            point(10., 20., 0, 0, 0.),
            point(26., 20., 1, 1, 1.),
            point(50., 20., 3, 0, 1.),
            point(10., 6., 0, 0, 0.),
        ];
        let xml = export_inkml("éi .", &points, "connected", 7, "fr").unwrap();
        let (doc, ann) = inkcommons_inkml::profile::read(&xml).unwrap();
        let view = View::new([64., 32.], 4., [0.14, -0.1]);
        let mut mask = vec![0; view.width * view.height];
        let boxes = draw(
            &doc,
            &ann,
            "éi .",
            |x, y| view.project([x.into(), y.into()]),
            &view,
            4.,
            &mut mask,
        )
        .unwrap();
        assert_eq!(boxes[2], None);
        let sample = |xy| {
            let [x, y] = view.project(xy);
            mask[y as usize * view.width + x as usize]
        };
        assert_eq!(sample([10., 13.]), 0);
        assert_eq!(sample([38., 20.]), 0);
        assert!(sample([18., 20.]) > 0);
        for p in points {
            let [x, y] = view.project([p.x, p.y]);
            let [l, t, r, b] = boxes[p.letter as usize].unwrap();
            assert!((l..r).contains(&(x as usize)) && (t..b).contains(&(y as usize)));
            let [sx, sy] = view.inverse([x.floor() + 0.5, y.floor() + 0.5]);
            assert!((sx - p.x).abs() < 1. && (sy - p.y).abs() < 1.);
        }
        let [l, _, r, _] = boxes[0].unwrap();
        let [a, _, b, _] = boxes[1].unwrap();
        assert!(l < a && r <= a + 1 && r < b);
        // Same pen at low and high pressure, away from the join.
        assert_eq!(sample([10., 8.5]), 0);
        assert!(sample([50., 22.5]) > 0);
    }
}
