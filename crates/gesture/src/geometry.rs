//! Geometry in screen coordinates. Keep f64 throughout, even for f32 input.
use crate::StrokeMatch;
use inkcommons_recognizer::{Ink, InkRange};

/// BODY in the pinned Cursive Latin planner.
pub const X_HEIGHT: f64 = 0.42;
const SAMPLES: usize = 32;

#[derive(Clone, Copy, Default)]
struct Point {
    x: f64,
    y: f64,
}

impl Point {
    fn distance(self, other: Self) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

pub struct Paths(Vec<Vec<Point>>);

impl Paths {
    pub fn from_ranges(ink: &Ink, ranges: &[InkRange]) -> Result<Self, &'static str> {
        let mut paths = Vec::new();
        for r in ranges {
            let mut path = Vec::new();
            for p in &ink.strokes[r.stroke as usize].points[r.start as usize..r.end as usize] {
                if !p.x.is_finite() || !p.y.is_finite() {
                    return Err("non-finite gesture coordinates");
                }
                path.push(Point {
                    x: p.x.into(),
                    y: p.y.into(),
                });
            }
            paths.push(path);
        }
        Ok(Self(paths))
    }

    /// Use the tallest continuous stroke so a delayed dot cannot
    /// turn an x-height letter into an ascender.
    pub fn body(&self) -> Body {
        self.0
            .iter()
            .map(|p| Body::measure(p))
            .max_by(|a, b| {
                a.height
                    .total_cmp(&b.height)
                    .then(a.width.total_cmp(&b.width))
            })
            .unwrap_or_default()
    }

    /// A split stroke can make the tallest fragment too short for fitting.
    pub fn height(&self) -> f64 {
        let ys = self.0.iter().flatten().map(|p| p.y);
        ys.clone().fold(f64::NEG_INFINITY, f64::max) - ys.fold(f64::INFINITY, f64::min)
    }

    /// Move the model to the writer's scale and slant. Centre the
    /// whole letter together to preserve relative positions of marks.
    fn aligned(&self, scale: f64, shear: f64, unit: f64) -> Vec<Vec<Point>> {
        let mut left = f64::INFINITY;
        let mut top = f64::INFINITY;
        let mut right = f64::NEG_INFINITY;
        let mut bottom = f64::NEG_INFINITY;
        let transform = |p: &Point| Point {
            x: (p.x - shear * p.y) * scale / unit,
            y: p.y * scale / unit,
        };
        for p in self.0.iter().flatten().map(transform) {
            left = left.min(p.x);
            right = right.max(p.x);
            top = top.min(p.y);
            bottom = bottom.max(p.y);
        }
        self.0
            .iter()
            .map(|path| {
                path.iter()
                    .map(transform)
                    .map(|p| Point {
                        x: p.x - (left + right) / 2.,
                        y: p.y - (top + bottom) / 2.,
                    })
                    .collect()
            })
            .collect()
    }
}

/// When the counts differ by one, look for a continuous stroke with
/// the same outer endpoints and samples on both sides of the break.
/// Never interpolate over a pen lift to test for a missing connection.
pub fn changed_lift(written: &Paths, expected: &Paths, scale: f64, shear: f64) -> Option<usize> {
    if written.0.len().abs_diff(expected.0.len()) != 1 {
        return None;
    }
    let a = written.aligned(1., 0., X_HEIGHT * scale);
    let b = expected.aligned(scale, shear, X_HEIGHT * scale);
    let (split, continuous) = if a.len() > b.len() { (a, b) } else { (b, a) };
    split.windows(2).zip(continuous).position(|(parts, path)| {
        let last = |p: &[Point]| *p.last().unwrap();
        let near = |p: Point, q: Point| p.distance(q) <= 0.2;
        near(parts[0][0], path[0])
            && near(last(&parts[1]), last(&path))
            && path
                .windows(2)
                .any(|w| near(last(&parts[0]), w[0]) && near(parts[1][0], w[1]))
    })
}

#[derive(Default)]
pub struct Body {
    pub height: f64,
    pub width: f64,
    pub slant: f64,
}

impl Body {
    fn measure(path: &[Point]) -> Self {
        let (mut top, mut bottom) = (path[0].y, path[0].y);
        let (mut left, mut right) = (path[0].x, path[0].x);
        for p in path {
            top = top.min(p.y);
            bottom = bottom.max(p.y);
            left = left.min(p.x);
            right = right.max(p.x);
        }
        // Regress x on upward displacement, integrating over |dy| so
        // pauses, resampling, stroke reversal and horizontal bars have
        // no weight of their own. Centre first for large translations.
        let (mut weight, mut x, mut y, mut xy, mut yy) = (0., 0., 0., 0., 0.);
        for w in path.windows(2) {
            let dx = w[1].x - w[0].x;
            let dy = w[0].y - w[1].y;
            let u = w[0].x - left + dx / 2.;
            let v = bottom - w[0].y + dy / 2.;
            let length = dy.abs();
            weight += length;
            x += length * u;
            y += length * v;
            xy += length * (u * v + dx * dy / 12.);
            yy += length * (v * v + dy * dy / 12.);
        }
        let variance = weight * yy - y * y;
        let slant = if variance > 0. {
            (weight * xy - x * y) / variance
        } else {
            0.
        };
        Self {
            height: bottom - top,
            width: right - left,
            slant,
        }
    }
}

// Fixed count bounds the DTW matrix independently of the input device.
// A stationary stroke (e.g. a single-sample dot) stays stationary.
fn sample(path: &[Point]) -> [Point; SAMPLES] {
    let length: f64 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut out = [path[0]; SAMPLES];
    let mut start = 0.;
    let mut i = 1;
    for w in path.windows(2) {
        let d = w[0].distance(w[1]);
        if d == 0. {
            continue;
        }
        while i < SAMPLES - 1 {
            let target = length * i as f64 / (SAMPLES - 1) as f64;
            if target > start + d {
                break;
            }
            let t = (target - start) / d;
            out[i] = Point {
                x: w[0].x + t * (w[1].x - w[0].x),
                y: w[0].y + t * (w[1].y - w[0].y),
            };
            i += 1;
        }
        start += d;
    }
    out[i..].fill(*path.last().unwrap());
    out
}

fn dtw(a: &[Point], b: &[Point]) -> f64 {
    let mut row = [f64::INFINITY; SAMPLES + 1];
    row[0] = 0.;
    for &p in a {
        let mut diagonal = row[0];
        row[0] = f64::INFINITY;
        for (j, &q) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = p.distance(q) + diagonal.min(above).min(row[j]);
            diagonal = above;
        }
    }
    row[SAMPLES] / SAMPLES as f64
}

fn pair(a: &[Point; SAMPLES], b: &[Point; SAMPLES], source: u32, model: u32) -> StrokeMatch {
    let last = SAMPLES - 1;
    let direct = a[0].distance(b[0]) + a[last].distance(b[last]);
    let flipped = a[0].distance(b[last]) + a[last].distance(b[0]);
    let mut reverse = *b;
    reverse.reverse();
    let forward = dtw(a, b);
    let backward = dtw(a, &reverse);
    // Closed loops have ambiguous endpoints. Require stronger path
    // evidence in that case, and ignore direction on tiny dots.
    let reversed = backward + 0.05 < forward
        && (flipped + 0.1 < direct || (b[0].distance(b[last]) < 0.1 && backward + 0.15 < forward));
    StrokeMatch {
        source_stroke: source,
        model_stroke: model,
        reversed,
        distance: if reversed { backward } else { forward },
    }
}

/// Minimum-cost one-to-one assignment, independent of capture order.
/// Each bit represents a used model stroke. The caller bounds n at 8.
pub fn match_strokes(
    source: (&Paths, &[InkRange]),
    model: (&Paths, &[InkRange]),
    scale: f64,
    shear: f64,
) -> Vec<StrokeMatch> {
    let sampled = |paths: Vec<Vec<Point>>| paths.iter().map(|p| sample(p)).collect::<Vec<_>>();
    let written = sampled(source.0.aligned(1., 0., X_HEIGHT * scale));
    let reference = sampled(model.0.aligned(scale, shear, X_HEIGHT * scale));
    let n = reference.len();
    let costs: Vec<Vec<_>> = written
        .iter()
        .zip(source.1)
        .map(|(a, r)| {
            reference
                .iter()
                .zip(model.1)
                .map(|(b, s)| pair(a, b, r.stroke, s.stroke))
                .collect()
        })
        .collect();
    let mut best = vec![(f64::INFINITY, 0); 1 << n];
    best[0].0 = 0.;
    for mask in 1usize..best.len() {
        let i = mask.count_ones() as usize - 1;
        for j in (0..n).rev() {
            let bit = 1 << j;
            if mask & bit != 0 {
                let score = best[mask ^ bit].0 + costs[i][j].distance;
                if score < best[mask].0 {
                    best[mask] = (score, j);
                }
            }
        }
    }
    let mut mask = best.len() - 1;
    let mut matches = Vec::new();
    for row in costs.into_iter().rev() {
        let j = best[mask].1;
        matches.push(row[j].clone());
        mask ^= 1 << j;
    }
    matches.reverse();
    matches
}
