//! M8.11 realism augmentation of synthetic formula lines.
//!
//! The M8.8 models, trained on engine ink, met real formulas with wider gaps
//! between the strokes of one symbol, symbols off their baseline, curved
//! baselines, script sizes outside the engine's range and freer shapes
//! ([M8.14 report](../../../eval/reports/m8.14-first-real-formulas.md)).
//! [`apply`] adds these variations to one laid-out line, in engine units,
//! before the page augmentation. Every displacement is relative to the
//! line's median symbol size (longer box side), so it does not depend on the hand's size.
//! Labels, strokes and relations stay as they are: only points move.

use crate::config::Bounds;
use fastrand::Rng;
use inkcommons_cursive::PenPoint;
use inkcommons_math::{LabelGraph, Relation};
use serde::{Deserialize, Serialize};

/// Bounds of the realism draws. Each `[low, high)` pair is a uniform draw,
/// and equal bounds give a constant. Lengths are in median symbol sizes
/// (longer box side) of the line.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Realism {
    /// Probability that a line gets the realism variations at all, so that
    /// part of the corpus keeps the engine's clean layout.
    pub probability: f64,
    /// Each stroke after the first of a multi-stroke symbol that does not
    /// touch the strokes before it moves away from them by this distance, in sizes of the symbol when it is
    /// smaller than the line median.
    pub stroke_gap: Bounds,
    /// Random offset of each later stroke of a multi-stroke symbol, on each
    /// axis. Half as much for a stroke that touches an earlier one.
    pub stroke_shift: f64,
    /// Random offset of each symbol, horizontal then vertical.
    pub symbol_shift: [f64; 2],
    /// Baseline slope across the line (height change from left to right
    /// end), signed, and curvature (height of the bow at the middle).
    pub baseline_slope: f64,
    pub baseline_curve: f64,
    /// Extra scale of every script and limit about the side that faces its
    /// base, and its vertical offset towards or away from the base.
    pub script_scale: Bounds,
    pub script_shift: f64,
    /// Per-symbol affine noise about the symbol centre: scale on each axis,
    /// shear and rotation in degrees, all as symmetric amplitudes.
    pub symbol_scale: f64,
    pub symbol_shear: f64,
    pub symbol_rotation_deg: f64,
    /// Per-stroke affine noise about the stroke centre, as above.
    pub stroke_scale: f64,
    pub stroke_rotation_deg: f64,
    /// Amplitude of a smooth displacement field per symbol.
    pub elastic: f64,
    /// M8.11b: step of a vertical random walk of the baseline from one
    /// symbol to the next, in writing order, so long lines wander up and down
    /// with everything written on them. 0 (the default) draws nothing, so
    /// earlier corpora are unchanged.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub baseline_wander: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Realism {
    pub fn validate(&self) -> Result<(), String> {
        let ordered = |[lo, hi]: Bounds, min: f64, max: f64| min <= lo && lo <= hi && hi <= max;
        let amp = |v: f64, max: f64| (0.0..=max).contains(&v);
        if !(0.0..=1.0).contains(&self.probability)
            || !ordered(self.stroke_gap, 0.0, 2.0)
            || !amp(self.stroke_shift, 1.0)
            || !amp(self.symbol_shift[0], 1.0)
            || !amp(self.symbol_shift[1], 1.0)
            || !amp(self.baseline_slope, 4.0)
            || !amp(self.baseline_curve, 4.0)
            || !ordered(self.script_scale, 0.5, 2.0)
            || !amp(self.script_shift, 1.0)
            || !amp(self.symbol_scale, 0.5)
            || !amp(self.symbol_shear, 1.0)
            || !amp(self.symbol_rotation_deg, 45.0)
            || !amp(self.stroke_scale, 0.5)
            || !amp(self.stroke_rotation_deg, 45.0)
            || !amp(self.elastic, 0.5)
            || !amp(self.baseline_wander, 0.5)
        {
            return Err("realism: probability within [0, 1], ordered bounds and amplitudes within their documented ranges".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Box2 {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

impl Box2 {
    fn of<'a>(points: impl IntoIterator<Item = &'a PenPoint>) -> Option<Box2> {
        points.into_iter().fold(None, |b, p| {
            Some(match b {
                None => Box2 {
                    x0: p.x,
                    y0: p.y,
                    x1: p.x,
                    y1: p.y,
                },
                Some(b) => Box2 {
                    x0: b.x0.min(p.x),
                    y0: b.y0.min(p.y),
                    x1: b.x1.max(p.x),
                    y1: b.y1.max(p.y),
                },
            })
        })
    }
    fn cx(&self) -> f64 {
        (self.x0 + self.x1) / 2.
    }
    fn cy(&self) -> f64 {
        (self.y0 + self.y1) / 2.
    }
}

/// Two strokes closer than this, in median symbol sizes, touch.
const TOUCH: f64 = 0.06;

fn signed(amplitude: f64, rng: &mut Rng) -> f64 {
    (2.0 * rng.f64() - 1.0) * amplitude
}

fn draw([lo, hi]: Bounds, rng: &mut Rng) -> f64 {
    lo + rng.f64() * (hi - lo)
}

/// Point ranges of each stroke: a stroke starts at a pen-up point or at
/// the first point, as in the page writer.
fn stroke_ranges(points: &[PenPoint]) -> Vec<std::ops::Range<usize>> {
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    for (k, p) in points.iter().enumerate() {
        if k == 0 || p.pen_down == 0 || points[k - 1].letter != p.letter {
            ranges.push(k..k + 1);
        } else if let Some(r) = ranges.last_mut() {
            r.end = k + 1;
        }
    }
    ranges
}

/// Apply an affine map about `(cx, cy)`: `[a b; c d]` then a translation.
fn affine(points: &mut [PenPoint], (cx, cy): (f64, f64), m: [f64; 4], (tx, ty): (f64, f64)) {
    for p in points {
        let (x, y) = (p.x - cx, p.y - cy);
        p.x = cx + m[0] * x + m[1] * y + tx;
        p.y = cy + m[2] * x + m[3] * y + ty;
    }
}

fn noise_matrix(scale: f64, shear: f64, rotation_deg: f64, rng: &mut Rng) -> [f64; 4] {
    let sx = 1.0 + signed(scale, rng);
    let sy = 1.0 + signed(scale, rng);
    let k = signed(shear, rng);
    let (sin, cos) = signed(rotation_deg, rng).to_radians().sin_cos();
    // Rotation · shear · scale.
    let (a, b, c, d) = (sx, k * sy, 0.0, sy);
    [
        cos * a - sin * c,
        cos * b - sin * d,
        sin * a + cos * c,
        sin * b + cos * d,
    ]
}

/// Symbols reached from `root` through any relation, `root` included.
fn subtree(graph: &LabelGraph, root: usize) -> Vec<usize> {
    let mut out = vec![root];
    let mut k = 0;
    while k < out.len() {
        let s = out[k];
        out.extend(
            graph
                .edges
                .iter()
                .filter(|e| e.parent == s)
                .map(|e| e.child),
        );
        k += 1;
    }
    out
}

/// Add the realism variations to one line laid out by the engine, whose
/// points carry the symbol index of `graph` in `letter`. Returns whether the
/// line was changed.
pub fn apply(points: &mut [PenPoint], graph: &LabelGraph, r: &Realism, rng: &mut Rng) -> bool {
    if points.is_empty() || graph.symbols.is_empty() || rng.f64() >= r.probability {
        return false;
    }
    let n = graph.symbols.len();
    let of_symbol = |points: &[PenPoint], s: usize| -> Option<Box2> {
        Box2::of(points.iter().filter(|p| p.letter as usize == s))
    };
    let mut heights: Vec<f64> = (0..n)
        .filter_map(|s| of_symbol(points, s))
        .map(|b| (b.y1 - b.y0).max(b.x1 - b.x0))
        .filter(|h| *h > 0.0)
        .collect();
    if heights.is_empty() {
        return false;
    }
    heights.sort_by(f64::total_cmp);
    let em = heights[heights.len() / 2];

    // 1. Shapes: per-stroke then per-symbol affine noise and a smooth field.
    let ranges = stroke_ranges(points);
    for range in &ranges {
        let part = &mut points[range.clone()];
        if let Some(b) = Box2::of(part.iter()) {
            let m = noise_matrix(r.stroke_scale, 0.0, r.stroke_rotation_deg, rng);
            affine(part, (b.cx(), b.cy()), m, (0.0, 0.0));
        }
    }
    for s in 0..n {
        let Some(b) = of_symbol(points, s) else {
            continue;
        };
        let m = noise_matrix(r.symbol_scale, r.symbol_shear, r.symbol_rotation_deg, rng);
        let amplitude = r.elastic * em * rng.f64();
        let (px, py) = (
            rng.f64() * std::f64::consts::TAU,
            rng.f64() * std::f64::consts::TAU,
        );
        let side = (b.x1 - b.x0).max(b.y1 - b.y0).max(1e-9);
        for p in points.iter_mut().filter(|p| p.letter as usize == s) {
            let (u, v) = ((p.x - b.x0) / side, (p.y - b.y0) / side);
            p.x += amplitude * (px + 3.0 * u + 2.0 * v).sin();
            p.y += amplitude * (py + 4.0 * u - v).sin();
        }
        let part: Vec<usize> = (0..points.len())
            .filter(|&k| points[k].letter as usize == s)
            .collect();
        for k in part {
            let p = &mut points[k];
            let (x, y) = (p.x - b.cx(), p.y - b.cy());
            p.x = b.cx() + m[0] * x + m[1] * y;
            p.y = b.cy() + m[2] * x + m[3] * y;
        }
    }

    // 2. Gaps between the strokes of one symbol.
    for s in 0..n {
        // Relative to the symbol itself when it is smaller than the line's
        // median, so that the dot of a division sign stays near its bar.
        let unit = of_symbol(points, s)
            .map(|b| (b.x1 - b.x0).max(b.y1 - b.y0).min(em))
            .unwrap_or(em);
        let own: Vec<&std::ops::Range<usize>> = ranges
            .iter()
            .filter(|rg| points[rg.start].letter as usize == s)
            .collect();
        for k in 1..own.len() {
            let before = Box2::of(own[..k].iter().flat_map(|rg| points[(*rg).clone()].iter()));
            let this = Box2::of(points[own[k].clone()].iter());
            let (Some(before), Some(this)) = (before, this) else {
                continue;
            };
            let (dx, dy) = (this.cx() - before.cx(), this.cy() - before.cy());
            let norm = dx.hypot(dy);
            let (ux, uy) = if norm > 1e-9 * em {
                (dx / norm, dy / norm)
            } else {
                let a = rng.f64() * std::f64::consts::TAU;
                (a.cos(), a.sin())
            };
            // Strokes that touch or cross an earlier stroke of the symbol (the
            // bowls of B, the bars of +) only shift a little, so that letters
            // stay whole. Separate strokes (the bars of =, the dot of i, the
            // letters of a function name) also move apart.
            let touching = own[..k].iter().any(|rg| {
                points[(*rg).clone()].iter().any(|p| {
                    points[own[k].clone()]
                        .iter()
                        .any(|q| (p.x - q.x).hypot(p.y - q.y) < TOUCH * em)
                })
            });
            let (gap, shift) = if touching {
                (0.0, 0.5 * r.stroke_shift)
            } else {
                (draw(r.stroke_gap, rng) * unit, r.stroke_shift)
            };
            let tx = gap * ux + signed(shift, rng) * unit;
            let ty = gap * uy + signed(shift, rng) * unit;
            for p in &mut points[own[k].clone()] {
                p.x += tx;
                p.y += ty;
            }
        }
    }

    // 3. Scripts and limits: scale each about the side facing its base,
    // outer scripts first so that nested ones scale with them.
    let bar = |s: usize| {
        graph.symbols[s].symbol.latex() == "-"
            && graph
                .edges
                .iter()
                .any(|e| e.parent == s && e.relation == Relation::Above)
    };
    for e in &graph.edges {
        let script = match e.relation {
            Relation::Sup | Relation::Sub => true,
            Relation::Above | Relation::Below => !bar(e.parent),
            _ => false,
        };
        if !script {
            continue;
        }
        let members = subtree(graph, e.child);
        let Some(base) = of_symbol(points, e.parent) else {
            continue;
        };
        let Some(b) = Box2::of(
            points
                .iter()
                .filter(|p| members.contains(&(p.letter as usize))),
        ) else {
            continue;
        };
        let f = draw(r.script_scale, rng);
        // Anchor: the script's edge nearest the base, vertically; its left
        // edge for corner scripts, its centre for limits.
        let ay = if (b.y0 - base.cy()).abs() < (b.y1 - base.cy()).abs() {
            b.y0
        } else {
            b.y1
        };
        let ax = match e.relation {
            Relation::Sup | Relation::Sub => b.x0,
            _ => b.cx(),
        };
        let away = if b.cy() < base.cy() { -1.0 } else { 1.0 };
        let ty = away * signed(r.script_shift, rng) * em;
        for p in points
            .iter_mut()
            .filter(|p| members.contains(&(p.letter as usize)))
        {
            p.x = ax + f * (p.x - ax);
            p.y = ay + f * (p.y - ay) + ty;
        }
    }

    // 4. Symbol offsets, then a sloped, bowed and wandering baseline under
    // each symbol.
    let line = Box2::of(points.iter()).expect("points");
    let width = (line.x1 - line.x0).max(em);
    let slope = signed(r.baseline_slope, rng) * em;
    let curve = signed(r.baseline_curve, rng) * em;
    let mut wander = 0.0;
    for s in 0..n {
        let Some(b) = of_symbol(points, s) else {
            continue;
        };
        let t = 2.0 * (b.cx() - line.x0) / width - 1.0;
        let dx = signed(r.symbol_shift[0], rng) * em;
        if r.baseline_wander > 0.0 {
            wander += signed(r.baseline_wander, rng) * em;
        }
        let dy =
            signed(r.symbol_shift[1], rng) * em + slope * t / 2.0 + curve * (1.0 - t * t) + wander;
        for p in points.iter_mut().filter(|p| p.letter as usize == s) {
            p.x += dx;
            p.y += dy;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64, y: f64, letter: u32, pen_down: u8) -> PenPoint {
        PenPoint {
            x,
            y,
            pressure: 0.5,
            time_ms: 0.0,
            letter,
            pen_down,
        }
    }

    fn quiet() -> Realism {
        Realism {
            probability: 1.0,
            stroke_gap: [0.0, 0.0],
            stroke_shift: 0.0,
            symbol_shift: [0.0, 0.0],
            baseline_slope: 0.0,
            baseline_curve: 0.0,
            script_scale: [1.0, 1.0],
            script_shift: 0.0,
            symbol_scale: 0.0,
            symbol_shear: 0.0,
            symbol_rotation_deg: 0.0,
            stroke_scale: 0.0,
            stroke_rotation_deg: 0.0,
            elastic: 0.0,
            baseline_wander: 0.0,
        }
    }

    /// `=` (two bars) then `x` with a superscript `2`.
    fn line() -> (Vec<PenPoint>, LabelGraph) {
        let graph = LabelGraph::from_latex("= x ^ { 2 }").unwrap();
        let points = vec![
            point(0.0, 0.4, 0, 0),
            point(1.0, 0.4, 0, 1),
            point(0.0, 0.6, 0, 0),
            point(1.0, 0.6, 0, 1),
            point(1.5, 0.0, 1, 0),
            point(2.5, 1.0, 1, 1),
            point(2.7, -0.5, 2, 0),
            point(3.1, -0.1, 2, 1),
        ];
        (points, graph)
    }

    #[test]
    fn quiet_settings_leave_the_line_unchanged() {
        let (mut points, graph) = line();
        let before = points.clone();
        assert!(apply(&mut points, &graph, &quiet(), &mut Rng::with_seed(1)));
        for (p, q) in points.iter().zip(&before) {
            assert!((p.x - q.x).abs() < 1e-12 && (p.y - q.y).abs() < 1e-12);
        }
    }

    #[test]
    fn stroke_gaps_push_the_second_bar_away_and_scripts_shrink_to_their_base() {
        let (mut points, graph) = line();
        let r = Realism {
            stroke_gap: [0.5, 0.5],
            script_scale: [0.5, 0.5],
            ..quiet()
        };
        apply(&mut points, &graph, &r, &mut Rng::with_seed(3));
        // The second bar moves down, away from the first, by half a symbol
        // height (the median is 1).
        assert!((points[2].y - 1.1).abs() < 1e-9, "{}", points[2].y);
        assert!((points[0].y - 0.4).abs() < 1e-9);
        // The superscript keeps its lower left corner and halves.
        assert!((points[6].x - 2.7).abs() < 1e-9 && (points[7].x - 2.9).abs() < 1e-9);
        assert!((points[7].y + 0.1).abs() < 1e-9 && (points[6].y + 0.3).abs() < 1e-9);
        // Labels and pen state never change.
        assert!(points
            .iter()
            .zip(line().0)
            .all(|(p, q)| p.letter == q.letter && p.pen_down == q.pen_down));
    }

    #[test]
    fn probability_zero_draws_nothing_and_bounds_are_checked() {
        let (mut points, graph) = line();
        let r = Realism {
            probability: 0.0,
            ..quiet()
        };
        assert!(!apply(&mut points, &graph, &r, &mut Rng::with_seed(1)));
        assert!(quiet().validate().is_ok());
        let bad = Realism {
            script_scale: [1.2, 0.8],
            ..quiet()
        };
        assert!(bad.validate().is_err());
    }

    #[test]
    fn the_baseline_wanders_symbol_by_symbol_and_moves_whole_symbols() {
        let (clean, graph) = line();
        let mut points = clean.clone();
        let r = Realism {
            baseline_wander: 0.2,
            ..quiet()
        };
        assert!(apply(&mut points, &graph, &r, &mut Rng::with_seed(3)));
        // Each symbol moves vertically as a whole, never horizontally.
        let offsets: Vec<f64> = (0..3)
            .map(|s| {
                let moved: Vec<(f64, f64)> = points
                    .iter()
                    .zip(&clean)
                    .filter(|(p, _)| p.letter == s)
                    .map(|(p, q)| (p.x - q.x, p.y - q.y))
                    .collect();
                assert!(moved
                    .iter()
                    .all(|(dx, dy)| dx.abs() < 1e-12 && (dy - moved[0].1).abs() < 1e-12));
                moved[0].1
            })
            .collect();
        assert!(
            offsets.windows(2).any(|w| (w[0] - w[1]).abs() > 1e-6),
            "{offsets:?}"
        );
        // Zero, the default, draws nothing: the line is unchanged and the
        // field is left out of manifests.
        let mut quiet_points = clean.clone();
        let mut rng = Rng::with_seed(3);
        assert!(apply(&mut quiet_points, &graph, &quiet(), &mut rng));
        assert_eq!(quiet_points, clean);
        assert!(!serde_json::to_string(&quiet()).unwrap().contains("wander"));
        assert!(Realism {
            baseline_wander: 0.6,
            ..quiet()
        }
        .validate()
        .is_err());
    }
}
