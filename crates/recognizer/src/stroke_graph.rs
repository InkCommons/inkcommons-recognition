//! Candidate stroke graph and fixed-size features of a maths region, shared
//! by training (`inkrec math-pairs`) and recognition.
//!
//! A region is a list of strokes in recogniser input order. Positions in
//! that list are the region's stroke indices. Version 1:
//!
//! - [`region_scale`] is the median, over the region's strokes, of the
//!   longer side of each stroke's bounding box. Lengths below are divided by
//!   it and clamped to `[-LIMIT, LIMIT]`, so a dot or a long fraction bar
//!   does not dominate.
//! - [`candidates`] pairs each stroke with the next [`TIME_NEIGHBOURS`]
//!   strokes in input order and with its [`SPACE_NEIGHBOURS`] nearest
//!   strokes by bounding box gap (ties to the earlier stroke). Pairs are
//!   `(a, b)` with `a < b`, sorted and unique.
//! - [`pair_features`] describe an ordered pair `(a, b)`, `a` written first:
//!   the two boxes, their offsets and overlaps, the smallest gap between
//!   sampled points, how far apart they were written, and the shape of both
//!   strokes in their common box ([`PAIR_FEATURES`] values).
//! - [`context_features`] describe a symbol in its line: the isolated
//!   [`symbol_features`] plus its size in scale units and the position of
//!   the strokes written just before and just after it
//!   ([`CONTEXT_FEATURES`] values). This separates symbols that differ only
//!   by size or position, such as `.` and `\cdot`.

use crate::symbol::{length, sample, symbol_features, SymbolFeatureError, SYMBOL_FEATURES};
use crate::{Ink, Point};
use inkcommons_math::Relation;

pub const STROKE_GRAPH_VERSION: u32 = 1;
/// Later strokes in input order paired with each stroke.
pub const TIME_NEIGHBOURS: usize = 2;
/// Nearest strokes by bounding box gap paired with each stroke.
pub const SPACE_NEIGHBOURS: usize = 4;
/// Points sampled per stroke for the pair shape.
pub const PAIR_POINTS: usize = 12;
/// Scale-unit values are clamped to `[-LIMIT, LIMIT]`.
pub const LIMIT: f32 = 8.;
/// Values per stroke pair.
pub const PAIR_FEATURES: usize = 19 + 4 * PAIR_POINTS + 1;
/// Values per neighbour in [`context_features`].
const NEIGHBOUR: usize = 6;
/// Values per symbol in context.
pub const CONTEXT_FEATURES: usize = SYMBOL_FEATURES + 2 + 2 * NEIGHBOUR;

/// Pair classes in output order: `none`, `merge`, then each relation `R`
/// (the earlier stroke's symbol is the parent) followed by `-R` (it is the
/// child).
pub fn pair_labels() -> Vec<String> {
    let mut labels = vec!["none".to_string(), "merge".to_string()];
    for r in Relation::ALL {
        labels.push(r.name().to_string());
        labels.push(format!("-{}", r.name()));
    }
    labels
}

/// Axis-aligned bounding box.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Box2 {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

impl Box2 {
    fn of<'a>(points: impl IntoIterator<Item = &'a Point>) -> Box2 {
        let mut b = Box2 {
            x0: f32::MAX,
            y0: f32::MAX,
            x1: f32::MIN,
            y1: f32::MIN,
        };
        for p in points {
            (b.x0, b.y0, b.x1, b.y1) = (b.x0.min(p.x), b.y0.min(p.y), b.x1.max(p.x), b.y1.max(p.y));
        }
        b
    }
    fn w(&self) -> f32 {
        self.x1 - self.x0
    }
    fn h(&self) -> f32 {
        self.y1 - self.y0
    }
    fn cx(&self) -> f32 {
        (self.x0 + self.x1) / 2.
    }
    fn cy(&self) -> f32 {
        (self.y0 + self.y1) / 2.
    }
    fn union(&self, o: &Box2) -> Box2 {
        Box2 {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }
    /// Euclidean gap between the boxes, 0 when they touch or overlap.
    fn gap(&self, o: &Box2) -> f32 {
        let dx = (o.x0 - self.x1).max(self.x0 - o.x1).max(0.);
        let dy = (o.y0 - self.y1).max(self.y0 - o.y1).max(0.);
        dx.hypot(dy)
    }
}

/// The strokes of a region, checked: known, non-empty and finite.
fn region<'a>(ink: &'a Ink, strokes: &[u32]) -> Result<Vec<&'a [Point]>, SymbolFeatureError> {
    if strokes.is_empty() {
        return Err(SymbolFeatureError::NoStrokes);
    }
    strokes
        .iter()
        .map(|&s| {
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
            Ok(stroke.points.as_slice())
        })
        .collect()
}

fn clamp(v: f32) -> f32 {
    v.clamp(-LIMIT, LIMIT)
}

/// Median of the longer box side of the region's strokes, or 1 when every
/// stroke is a point.
pub fn region_scale(ink: &Ink, strokes: &[u32]) -> Result<f32, SymbolFeatureError> {
    let mut sides: Vec<f32> = region(ink, strokes)?
        .iter()
        .map(|s| {
            let b = Box2::of(s.iter());
            b.w().max(b.h())
        })
        .collect();
    sides.sort_by(f32::total_cmp);
    let n = sides.len();
    let median = if n % 2 == 1 {
        sides[n / 2]
    } else {
        (sides[n / 2 - 1] + sides[n / 2]) / 2.
    };
    Ok(if median > 0. && median.is_finite() {
        median
    } else {
        1.
    })
}

/// Candidate pairs of region stroke indices, `(a, b)` with `a < b`.
pub fn candidates(ink: &Ink, strokes: &[u32]) -> Result<Vec<(u32, u32)>, SymbolFeatureError> {
    let parts = region(ink, strokes)?;
    let boxes: Vec<Box2> = parts.iter().map(|s| Box2::of(s.iter())).collect();
    let n = boxes.len();
    let mut pairs = Vec::new();
    for a in 0..n {
        for b in a + 1..n.min(a + 1 + TIME_NEIGHBOURS) {
            pairs.push((a as u32, b as u32));
        }
        let mut near: Vec<(f32, usize)> = (0..n)
            .filter(|&b| b != a)
            .map(|b| (boxes[a].gap(&boxes[b]), b))
            .collect();
        near.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        for &(_, b) in near.iter().take(SPACE_NEIGHBOURS) {
            pairs.push((a.min(b) as u32, a.max(b) as u32));
        }
    }
    pairs.sort_unstable();
    pairs.dedup();
    Ok(pairs)
}

/// Features of the ordered pair of region strokes `(a, b)`, `a` written
/// first, with the region scale `scale`.
pub fn pair_features(
    ink: &Ink,
    strokes: &[u32],
    a: u32,
    b: u32,
    scale: f32,
) -> Result<[f32; PAIR_FEATURES], SymbolFeatureError> {
    let pick = |i: u32| -> Result<&[Point], SymbolFeatureError> {
        let s = *strokes
            .get(i as usize)
            .ok_or(SymbolFeatureError::UnknownStroke(i))?;
        Ok(region(ink, &[s])?[0])
    };
    let (pa, pb) = (pick(a)?, pick(b)?);
    if !(scale > 0. && scale.is_finite()) {
        return Err(SymbolFeatureError::NonFinite);
    }
    let (ba, bb) = (Box2::of(pa.iter()), Box2::of(pb.iter()));
    let u = |v: f32| clamp(v / scale);
    let overlap = |lo_a: f32, hi_a: f32, lo_b: f32, hi_b: f32| {
        let o = (hi_a.min(hi_b) - lo_a.max(lo_b)).max(0.);
        let base = (hi_a - lo_a).min(hi_b - lo_b).max(0.1 * scale);
        (o / base).min(1.)
    };
    let mut sa = Vec::with_capacity(PAIR_POINTS);
    let mut sb = Vec::with_capacity(PAIR_POINTS);
    sample(pa, PAIR_POINTS, &mut sa);
    sample(pb, PAIR_POINTS, &mut sb);
    let closest = sa
        .iter()
        .flat_map(|p| sb.iter().map(move |q| (p.0 - q.0).hypot(p.1 - q.1)))
        .fold(f32::MAX, f32::min);
    let apart = (b as f32 - a as f32).abs();
    let head = [
        u(ba.w()),
        u(ba.h()),
        u(bb.w()),
        u(bb.h()),
        u(bb.cx() - ba.cx()),
        u(bb.cy() - ba.cy()),
        u(bb.x0 - ba.x1),
        u(bb.x0 - ba.x0),
        u(bb.x1 - ba.x1),
        u(bb.y0 - ba.y0),
        u(bb.y1 - ba.y1),
        u(bb.y0 - ba.y1),
        u(ba.y0 - bb.y1),
        overlap(ba.x0, ba.x1, bb.x0, bb.x1),
        overlap(ba.y0, ba.y1, bb.y0, bb.y1),
        u(closest),
        apart.min(LIMIT) / LIMIT,
        f32::from(u8::from(apart == 1.)),
        u(length(pa) - length(pb)),
    ];
    let mut out = [0f32; PAIR_FEATURES];
    out[..head.len()].copy_from_slice(&head);
    let both = ba.union(&bb);
    let side = both.w().max(both.h());
    let side = if side > 0. { side } else { 1. };
    let mut k = head.len();
    for (x, y) in sa.iter().chain(&sb) {
        out[k] = (x - both.cx()) / side;
        out[k + 1] = (y - both.cy()) / side;
        k += 2;
    }
    out[k] = if both.w() + both.h() > 0. {
        both.h() / (both.w() + both.h())
    } else {
        0.5
    };
    debug_assert_eq!(k + 1, PAIR_FEATURES);
    if out.iter().any(|v| !v.is_finite()) {
        return Err(SymbolFeatureError::NonFinite);
    }
    Ok(out)
}

/// Features of the symbol made of the region strokes `symbol` (region
/// indices, in writing order) in the context of its line. The neighbours
/// are the region strokes just before the symbol's first stroke and just
/// after its last one that do not belong to it.
pub fn context_features(
    ink: &Ink,
    strokes: &[u32],
    symbol: &[u32],
    scale: f32,
) -> Result<[f32; CONTEXT_FEATURES], SymbolFeatureError> {
    let global: Vec<u32> = symbol
        .iter()
        .map(|&i| {
            strokes
                .get(i as usize)
                .copied()
                .ok_or(SymbolFeatureError::UnknownStroke(i))
        })
        .collect::<Result<_, _>>()?;
    let isolated = symbol_features(ink, &global)?;
    if !(scale > 0. && scale.is_finite()) {
        return Err(SymbolFeatureError::NonFinite);
    }
    let parts = region(ink, &global)?;
    let own = parts
        .iter()
        .map(|s| Box2::of(s.iter()))
        .reduce(|a, b| a.union(&b))
        .expect("a symbol has strokes");
    let u = |v: f32| clamp(v / scale);
    let mut out = [0f32; CONTEXT_FEATURES];
    out[..SYMBOL_FEATURES].copy_from_slice(&isolated);
    out[SYMBOL_FEATURES] = u(own.w());
    out[SYMBOL_FEATURES + 1] = u(own.h());
    let first = *symbol.iter().min().expect("non-empty");
    let last = *symbol.iter().max().expect("non-empty");
    let before = (0..first).rev().find(|i| !symbol.contains(i));
    let after = (last + 1..strokes.len() as u32).find(|i| !symbol.contains(i));
    for (slot, neighbour) in [before, after].into_iter().enumerate() {
        let at = SYMBOL_FEATURES + 2 + slot * NEIGHBOUR;
        let Some(i) = neighbour else {
            continue;
        };
        let b = Box2::of(region(ink, &[strokes[i as usize]])?[0].iter());
        out[at..at + NEIGHBOUR].copy_from_slice(&[
            1.,
            u(b.cx() - own.cx()),
            u(b.cy() - own.cy()),
            u(b.y0 - own.y0),
            u(b.y1 - own.y1),
            u(b.h()),
        ]);
    }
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
            points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        }
    }

    /// `x = 1 .`: two crossing strokes, two bars, a vertical one, a dot.
    fn line() -> Ink {
        Ink {
            strokes: vec![
                stroke(&[(0., 0.), (10., 10.)]),
                stroke(&[(10., 0.), (0., 10.)]),
                stroke(&[(20., 3.), (30., 3.)]),
                stroke(&[(20., 7.), (30., 7.)]),
                stroke(&[(40., 0.), (40., 10.)]),
                stroke(&[(45., 10.)]),
            ],
        }
    }

    #[test]
    fn scale_is_the_median_stroke_size() {
        let ink = line();
        // Sides 10, 10, 10, 10, 10 and 0.
        assert_eq!(region_scale(&ink, &[0, 1, 2, 3, 4, 5]).unwrap(), 10.);
        assert_eq!(region_scale(&ink, &[5]).unwrap(), 1.);
        assert_eq!(region_scale(&ink, &[0, 5]).unwrap(), 5.);
        assert!(region_scale(&ink, &[]).is_err());
        assert!(region_scale(&ink, &[9]).is_err());
    }

    #[test]
    fn candidates_join_time_and_space_neighbours() {
        let ink = line();
        let all = [0, 1, 2, 3, 4, 5];
        let pairs = candidates(&ink, &all).unwrap();
        // Time: every stroke with the next two.
        for a in 0..6u32 {
            for b in a + 1..(a + 3).min(6) {
                assert!(pairs.contains(&(a, b)), "{a} {b}");
            }
        }
        assert!(pairs.windows(2).all(|w| w[0] < w[1]));
        assert!(pairs.iter().all(|&(a, b)| a < b && b < 6));
        // Region indices, not document indices.
        let sub = candidates(&ink, &[4, 5]).unwrap();
        assert_eq!(sub, [(0, 1)]);
    }

    #[test]
    fn pair_features_describe_a_bar_above_a_bar() {
        let ink = line();
        let all = [0, 1, 2, 3, 4, 5];
        let f = pair_features(&ink, &all, 2, 3, 10.).unwrap();
        // Same widths, flat boxes, second bar 0.4 below the first.
        assert_eq!(&f[..6], &[1., 0., 1., 0., 0., 0.4]);
        assert_eq!(f[13], 1., "full horizontal overlap");
        assert_eq!(f[15], 0.4, "closest points 4 apart");
        assert_eq!((f[16], f[17]), (1. / LIMIT, 1.));
        // Shape: the first point of each bar, in the 10 x 4 common box.
        assert_eq!((f[19], f[20]), (-0.5, -0.2));
        assert_eq!(
            (f[19 + 2 * PAIR_POINTS], f[20 + 2 * PAIR_POINTS]),
            (-0.5, 0.2)
        );
        assert_eq!(f[PAIR_FEATURES - 1], 4. / 14.);
        // Far strokes are clamped.
        let far = pair_features(&ink, &all, 0, 5, 1.).unwrap();
        assert_eq!(far[4], LIMIT);
        assert!(pair_features(&ink, &all, 0, 9, 10.).is_err());
    }

    #[test]
    fn context_sees_where_a_dot_sits() {
        let ink = line();
        let all = [0, 1, 2, 3, 4, 5];
        // The dot: after the 1, nothing after it.
        let f = context_features(&ink, &all, &[5], 10.).unwrap();
        let at = SYMBOL_FEATURES + 2;
        assert_eq!(&f[SYMBOL_FEATURES..at], &[0., 0.]);
        // The 1 before it: present, 0.5 to the left, centred 0.5 higher,
        // top 1 higher, same bottom, height 1.
        assert_eq!(&f[at..at + NEIGHBOUR], &[1., -0.5, -0.5, -1., 0., 1.]);
        assert_eq!(&f[at + NEIGHBOUR..], &[0.; NEIGHBOUR]);
        // The cross skips its own strokes: no stroke before, the bar after.
        let x = context_features(&ink, &all, &[0, 1], 10.).unwrap();
        assert_eq!(&x[at..at + NEIGHBOUR], &[0.; NEIGHBOUR]);
        assert_eq!(x[at + NEIGHBOUR], 1.);
        assert_eq!(
            &x[..SYMBOL_FEATURES],
            &symbol_features(&ink, &[0, 1]).unwrap()
        );
    }
}
