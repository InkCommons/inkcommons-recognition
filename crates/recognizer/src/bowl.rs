//! Experimental features for a lowercase bowl and descender.
//! Measured on original, screen-oriented samples. No ink is rewritten.
use crate::Point;

/// Bound the segment-pair scan per isolated glyph.
pub const MAX_POINTS: usize = 1024;

/// Original sample indices of the three upper landmarks.
#[derive(Debug, PartialEq)]
pub struct Bowl {
    pub left: usize,
    pub bottom: usize,
    pub tip: usize,
}

/// Screen coordinates. Ignore small reversals and the first hook of a g.
/// Look for a down-up-down movement wholly above the middle of the glyph.
pub fn detect(p: &[Point]) -> Option<Bowl> {
    if p.len() > MAX_POINTS || p.iter().any(|q| !q.x.is_finite() || !q.y.is_finite()) {
        return None;
    }
    let top = p.iter().map(|q| q.y).reduce(f32::min)?;
    let height = p.iter().map(|q| q.y).reduce(f32::max)? - top;
    if !height.is_finite() || height * 0.1 <= 0.0 {
        return None;
    }
    let threshold = height * 0.1;
    let mut first_y = p[0].y;
    let mut bottom = 0;
    let mut tip = None;
    for (i, q) in p.iter().enumerate() {
        if let Some(t) = tip {
            let peak: Point = p[t];
            if q.y - peak.y >= threshold {
                let left = (0..bottom).min_by(|&a, &b| p[a].x.total_cmp(&p[b].x))?;
                return (p[left].x < peak.x).then_some(Bowl {
                    left,
                    bottom,
                    tip: t,
                });
            }
            if q.y < peak.y {
                tip = Some(i);
            }
        } else if q.y > p[bottom].y {
            bottom = i;
        } else if p[bottom].y - q.y >= threshold {
            // A leading upward hook can also start with a local maximum.
            if p[bottom].y - first_y >= threshold {
                tip = Some(i);
            } else {
                bottom = i;
            }
        }
        first_y = first_y.min(q.y);
        if q.y > top + 0.5 * height {
            break;
        }
    }
    None
}

// Closed segments, including touching endpoints and retracing. Use the
// original polyline rather than the recogniser's resampled time steps.
fn contact(a: Point, b: Point, c: Point, d: Point) -> bool {
    fn side(a: Point, b: Point, q: Point) -> f64 {
        let (x, y) = (f64::from(a.x), f64::from(a.y));
        (f64::from(b.x) - x) * (f64::from(q.y) - y) - (f64::from(b.y) - y) * (f64::from(q.x) - x)
    }
    let overlap = |a: f32, b: f32, c: f32, d: f32| a.min(b) <= c.max(d) && c.min(d) <= a.max(b);
    overlap(a.x, b.x, c.x, d.x)
        && overlap(a.y, b.y, c.y, d.y)
        && side(a, b, c) * side(a, b, d) <= 0.
        && side(c, d, a) * side(c, d, b) <= 0.
}

fn touches(p: &[Point], b: &Bowl, cut: usize) -> bool {
    let incoming = &p[cut..=b.left];
    let returning = &p[b.bottom..=b.tip];
    if incoming.len() == 1 {
        return returning
            .windows(2)
            .any(|s| contact(p[cut], p[cut], s[0], s[1]));
    }
    incoming.windows(2).any(|a| {
        returning
            .windows(2)
            .any(|s| contact(a[0], a[1], s[0], s[1]))
    })
}

// Distance from the top of the returning upstroke to the incoming arc,
// divided by bowl depth. A small gap is evidence, not a closure verdict.
fn gap(p: &[Point], b: &Bowl, cut: usize) -> f64 {
    let tip = p[b.tip];
    let x = f64::from(tip.x);
    let y = f64::from(tip.y);
    let mut distance = (x - f64::from(p[cut].x)).hypot(y - f64::from(p[cut].y));
    for pair in p[cut..=b.left].windows(2) {
        let ax = f64::from(pair[0].x);
        let ay = f64::from(pair[0].y);
        let dx = f64::from(pair[1].x) - ax;
        let dy = f64::from(pair[1].y) - ay;
        let len2 = dx * dx + dy * dy;
        if len2 > 0.0 {
            let t = (((x - ax) * dx + (y - ay) * dy) / len2).clamp(0.0, 1.0);
            distance = distance.min((x - ax - t * dx).hypot(y - ay - t * dy));
        }
    }
    distance / (f64::from(p[b.bottom].y) - y)
}

/// Signed areas are divided by the respective bounding box area. Positive
/// is clockwise in screen coordinates. A straight line has zero area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Evidence {
    pub gap: f64,
    pub contact: bool,
    pub upper_area: f64,
    pub lower_area: f64,
    /// Fraction of the descent climbed back up by the end of the stroke.
    pub recovery: f64,
}

// Conservative geometric prior. A clockwise lower loop with a substantial
// rise back towards the baseline distinguishes these cursive hands from a
// typical 9. Abstain on the middle range of upper openings.
pub(crate) fn supports(e: Evidence, letter: char) -> bool {
    if e.upper_area > -0.15 || e.lower_area < 0.1 || e.recovery < 0.35 {
        return false;
    }
    match letter {
        'g' => e.contact || e.gap <= 0.35,
        'y' => !e.contact && e.gap >= 0.65,
        _ => false,
    }
}

pub(crate) fn signed_area(points: &[Point]) -> f64 {
    let a = points[0];
    let (mut x0, mut x1, mut y0, mut y1) = (a.x, a.x, a.y, a.y);
    let rel = |q: Point| {
        (
            f64::from(q.x) - f64::from(a.x),
            f64::from(q.y) - f64::from(a.y),
        )
    };
    let mut twice = 0.;
    let (mut u, mut v) = (0., 0.);
    for &p in points {
        x0 = x0.min(p.x);
        x1 = x1.max(p.x);
        y0 = y0.min(p.y);
        y1 = y1.max(p.y);
        let (x, y) = rel(p);
        twice += u * y - v * x;
        (u, v) = (x, y);
    }
    let area = (f64::from(x1) - f64::from(x0)) * (f64::from(y1) - f64::from(y0));
    if area > 0. {
        twice / (2. * area)
    } else {
        0.
    }
}

impl Bowl {
    /// Keep landmark indices fixed when measuring a shortened incoming arc.
    /// A cut of zero measures the original. Invalid landmarks return None.
    pub fn measure(&self, p: &[Point], cut: usize) -> Option<Evidence> {
        if p.len() > MAX_POINTS
            || cut > self.left
            || self.left >= self.bottom
            || self.bottom >= self.tip
            || self.tip >= p.len()
            || p.iter().any(|q| !q.x.is_finite() || !q.y.is_finite())
            || p[self.bottom].y <= p[self.tip].y
        {
            return None;
        }
        let tail = &p[self.tip..];
        let low = f64::from(tail.iter().map(|q| q.y).reduce(f32::max)?);
        let depth = low - f64::from(p[self.tip].y);
        if depth <= 0. {
            return None;
        }
        Some(Evidence {
            gap: gap(p, self, cut),
            contact: touches(p, self, cut),
            upper_area: signed_area(&p[cut..=self.tip]),
            lower_area: signed_area(tail),
            recovery: (low - f64::from(tail.last()?.y)) / depth,
        })
    }
}
/// Optional suggestion from [crate::CtcRecognizer::recognize_with_joined_hint].
/// This is separate from the ranked recognition and its confidence scores.
#[derive(Clone, Debug, PartialEq)]
pub struct JoinedHint {
    /// Alternative for review. Only the last letter differs.
    pub text: String,
    /// Common suffix of the two dense alignments, in original ink coordinates.
    pub range: crate::InkRange,
    /// Geometry measured within that suffix.
    pub evidence: Evidence,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_the_bowl_keeps_the_descender() {
        for scale in [1.0, 3.0] {
            let p = [
                (2., 0.),
                (0., 0.),
                (0., 0.),
                (0., 1.),
                (1., 2.),
                (2., 0.),
                (2., 5.),
                (1., 6.),
                (0., 5.),
                (3., 3.),
            ]
            .map(|(x, y)| Point::new(scale * x + 17., scale * y + 4.));
            let b = detect(&p).unwrap();
            assert_eq!(
                b,
                Bowl {
                    left: 1,
                    bottom: 4,
                    tip: 5
                }
            );
            assert_eq!(gap(&p, &b, 0), 0.);
            assert!(touches(&p, &b, 0));
            assert_eq!(gap(&p, &b, 1), 1.);
            assert_eq!(gap(&p[1..], &detect(&p[1..]).unwrap(), 0), 1.);
        }
    }

    #[test]
    fn contact_before_the_return_tip_differs_from_a_small_gap() {
        let p = [
            (3., 1.),
            (0., 1.),
            (0., 2.),
            (1., 3.),
            (2., 2.),
            (2., 0.),
            (2., 7.),
        ]
        .map(|(x, y)| Point::new(x, y));
        let b = detect(&p).unwrap();
        assert!(gap(&p, &b, 0) > 0.);
        assert!(touches(&p, &b, 0));
        assert!(!touches(&p, &b, 1));
        let mut near = p;
        near[0].x = 1.5;
        assert!(!touches(&near, &b, 0));
        assert!(contact(p[0], p[1], p[1], p[0]));
        assert!(!contact(p[0], p[0], p[1], p[1]));
    }

    #[test]
    fn reject_unbounded_or_invalid_samples() {
        let mut p = [
            Point::new(0., 0.),
            Point::new(0., 2.),
            Point::new(1., 0.),
            Point::new(1., 6.),
        ];
        let b = detect(&p).unwrap();
        assert_eq!(b.measure(&p, 1), None);
        assert_eq!(b.measure(&p[..2], 0), None);
        assert_eq!(detect(&p.repeat(MAX_POINTS / 4 + 1)), None);
        p[1].x = f32::NAN;
        assert_eq!(detect(&p), None);
        assert_eq!(b.measure(&p, 0), None);
    }

    #[test]
    fn a_lower_loop_alone_is_not_an_upper_turn() {
        assert_eq!(detect(&[]), None);
        assert_eq!(detect(&[Point::new(1., 1.); 5]), None);
        let p = [(1., 0.), (2., 4.), (1., 6.), (0., 5.), (3., 3.)].map(|(x, y)| Point::new(x, y));
        assert_eq!(detect(&p), None);
    }
}
