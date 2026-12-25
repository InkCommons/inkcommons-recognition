//! Open drawings (#322): arcs and wide open curves, arrows in one or two
//! strokes and underlines. Each detector needs a shape that letters, digits
//! and maths symbols of ordinary size do not have, so ambiguous ink stays
//! text or unresolved rather than becoming a drawing.
use super::graph::{Graph, Node};
use crate::{Point, Stroke};

/// Direction changes along a stroke resampled every `step` of arc length:
/// turns above 45 degrees (corners), above 90 degrees (sharp, with the
/// arc-length fraction where each occurs) and above 135 degrees (cusps).
struct Turns {
    corners: usize,
    sharp: Vec<f64>,
    cusps: usize,
}

fn turns(points: &[Point], step: f64) -> Turns {
    let mut samples = vec![(points[0].x as f64, points[0].y as f64)];
    let mut travelled = 0.;
    let mut total = 0.;
    for w in points.windows(2) {
        total += ((w[1].x - w[0].x) as f64).hypot((w[1].y - w[0].y) as f64);
    }
    let mut at = vec![0.];
    for w in points.windows(2) {
        let (x, y) = (w[1].x as f64, w[1].y as f64);
        travelled += ((w[1].x - w[0].x) as f64).hypot((w[1].y - w[0].y) as f64);
        if travelled - at.last().unwrap() >= step {
            samples.push((x, y));
            at.push(travelled);
        }
    }
    let mut out = Turns {
        corners: 0,
        sharp: Vec::new(),
        cusps: 0,
    };
    for k in 1..samples.len().saturating_sub(1) {
        let (a, b, c) = (samples[k - 1], samples[k], samples[k + 1]);
        let (u, v) = ((b.0 - a.0, b.1 - a.1), (c.0 - b.0, c.1 - b.1));
        let cos = (u.0 * v.0 + u.1 * v.1) / (u.0.hypot(u.1) * v.0.hypot(v.1));
        if cos < 0.7 {
            out.corners += 1;
        }
        if cos < 0. {
            out.sharp.push(if total > 0. { at[k] / total } else { 0. });
        }
        if cos < -0.7 {
            out.cusps += 1;
        }
    }
    out
}

/// A wide open curve without corners: an arc over a word or a long
/// smooth line. Cursive words are at least 2.2 times longer than their
/// extent; a radical or a printed `v` has a corner.
fn open_curve(a: Node, stroke: &Stroke, h: f64) -> bool {
    !a.flat()
        && a.w() >= 1.5 * h
        && a.w() >= 1.5 * a.h()
        && a.length <= 1.7 * a.w()
        && turns(&stroke.points, 0.1 * h).corners == 0
}

/// An arrow drawn without lifting the pen: a long straight run, then a
/// head of at least two sharp turns, one of them a cusp, all in the last
/// third of the stroke.
fn arrow(a: Node, stroke: &Stroke, h: f64) -> bool {
    let extent = a.w().max(a.h());
    if extent < 1.8 * h || a.length > 1.8 * extent {
        return false;
    }
    let t = turns(&stroke.points, 0.08 * h);
    t.cusps >= 1 && t.sharp.len() >= 2 && t.sharp.iter().all(|&s| s >= 0.65)
}

/// A long straight shaft and a separate head written just before or after
/// it: one stroke of two arms whose vertex touches an end of the shaft and
/// whose arms point back along it. Maths arrows such as `\to` are shorter.
fn two_stroke_arrow(g: &Graph, ink: &[Stroke], shaft: usize, head: usize) -> bool {
    let h = g.height;
    let (s, k) = (g.nodes[shaft], g.nodes[head]);
    let (sp, kp) = (&ink[shaft].points, &ink[head].points);
    if sp.len() < 2 || kp.len() < 3 || s.chord < 1.6 * h || s.length > 1.1 * s.chord {
        return false;
    }
    let size = k.w().max(k.h());
    size <= 0.5 * s.chord && head_at_end(g, ink, shaft, head)
}

// A head of two arms written in one stroke, whose vertex touches an end of
// the straight `shaft` and whose arms point back along it.
fn head_at_end(g: &Graph, ink: &[Stroke], shaft: usize, head: usize) -> bool {
    let h = g.height;
    let (s, k) = (g.nodes[shaft], g.nodes[head]);
    let (sp, kp) = (&ink[shaft].points, &ink[head].points);
    let size = k.w().max(k.h());
    if sp.len() < 2 || kp.len() < 3 || s.chord <= 0. || size < 0.15 * h || k.length > 3. * size {
        return false;
    }
    let p = |q: &Point| (q.x as f64, q.y as f64);
    let (start, end) = (p(&sp[0]), p(sp.last().unwrap()));
    let d = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1);
    // The head points away from the shaft at whichever end it touches.
    [(start, end), (end, start)].iter().any(|&(tip, tail)| {
        let dir = ((tip.0 - tail.0) / s.chord, (tip.1 - tail.1) / s.chord);
        let along = |q: (f64, f64)| (q.0 - tip.0) * dir.0 + (q.1 - tip.1) * dir.1;
        let vertex = kp
            .iter()
            .map(p)
            .max_by(|&a, &b| along(a).total_cmp(&along(b)))
            .unwrap();
        let (first, last) = (p(&kp[0]), p(kp.last().unwrap()));
        let across = |q: (f64, f64)| (q.0 - tip.0) * -dir.1 + (q.1 - tip.1) * dir.0;
        d(vertex, tip) <= 0.25 * h
            && along(first) < -0.3 * size
            && along(last) < -0.3 * size
            && across(first) * across(last) < 0.
    })
}

/// Append open drawings to `drawings` and set `taken` for their strokes.
/// Strokes already taken are skipped.
pub(super) fn open(ink: &[Stroke], g: &Graph, taken: &mut [bool], drawings: &mut Vec<Vec<u32>>) {
    let h = g.height;
    let n = g.nodes.len();
    for i in 0..n {
        if taken[i] || ink[i].points.len() < 2 {
            continue;
        }
        let a = g.nodes[i];
        // A head written right after or right before a long shaft.
        let partner = [i + 1, i.wrapping_sub(1)]
            .into_iter()
            .filter(|&j| j < n && !taken[j] && ink[j].points.len() >= 3)
            .find(|&j| two_stroke_arrow(g, ink, i, j));
        if let Some(j) = partner {
            taken[i] = true;
            taken[j] = true;
            drawings.push(vec![i.min(j) as u32, i.max(j) as u32]);
        } else if open_curve(a, &ink[i], h) || arrow(a, &ink[i], h) {
            taken[i] = true;
            drawings.push(vec![i as u32]);
        }
    }
}

/// An underline: a straight or gently waving horizontal stroke just under
/// text it mostly spans, with no text just below it (a fraction bar).
pub(super) fn underline(
    g: &Graph,
    ink: &[Stroke],
    i: usize,
    line_body: impl Fn(usize) -> bool,
    drawn: impl Fn(usize) -> bool,
) -> bool {
    let h = g.height;
    let bar = g.nodes[i];
    let low = bar.flat()
        || (bar.h() <= 0.3 * bar.w()
            && bar.length <= 1.3 * bar.w()
            && turns(&ink[i].points, 0.2 * h).cusps == 0);
    if !low || bar.w() < 0.85 * h {
        return false;
    }
    let mut covered = 0.;
    let mut below = false;
    for &j in &g.neighbours[i] {
        if !line_body(j) {
            continue;
        }
        let b = g.nodes[j];
        let overlap = bar.right.min(b.right) - bar.left.max(b.left);
        if overlap <= 0. {
            continue;
        }
        // Below the baseline: not the bottom bar of a capital such as `E`.
        let under = bar.y() - super::reference(b);
        if (0.05 * h..=0.8 * h).contains(&under) && b.top < bar.top {
            covered += overlap;
        }
    }
    // Anything but a drawing written just below makes it a fraction bar.
    for &j in &g.neighbours[i] {
        let b = g.nodes[j];
        if drawn(j) {
            continue;
        }
        let overlap = bar.right.min(b.right) - bar.left.max(b.left);
        if overlap > 0. && b.h() > 0. && (0.0..0.8 * h).contains(&(b.top - bar.bottom)) {
            below = true;
        }
    }
    !below && covered >= 0.5 * bar.w()
}

type Bounds = (f64, f64, f64, f64);

fn bounds(a: Node) -> Bounds {
    (a.left, a.top, a.right, a.bottom)
}

fn union(a: Bounds, b: Bounds) -> Bounds {
    (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
}

// Gap between two boxes, zero when they touch or overlap.
fn apart(a: Bounds, b: Bounds) -> f64 {
    let dx = (a.0 - b.2).max(b.0 - a.2).max(0.);
    let dy = (a.1 - b.3).max(b.1 - a.3).max(0.);
    dx.max(dy)
}

fn straight(a: Node) -> bool {
    a.chord > 0. && a.length <= 1.1 * a.chord
}

/// A drawn shape smaller than the closed contours of [`super::regions`]: a
/// closed stroke at least `least` page heights across that is a rectangle or
/// triangle (three or more corners on straight sides) or a circle (a
/// nearly constant distance from its centre). Cursive capitals are smaller
/// and have loops.
fn closed_shape(a: Node, stroke: &Stroke, h: f64, least: f64) -> bool {
    let extent = a.w().max(a.h());
    if extent < least * h || a.w().min(a.h()) < 0.4 * extent || a.chord > 0.15 * extent {
        return false;
    }
    let t = turns(&stroke.points, 0.1 * h);
    // The signed area keeps the outline one loop: the two lobes of an 8
    // turn opposite ways and cancel. Taken from the first point, the
    // closing edge adds nothing.
    let first = stroke.points[0];
    let at = |p: &Point| (p.x as f64 - first.x as f64, p.y as f64 - first.y as f64);
    let area = stroke
        .points
        .windows(2)
        .map(|p| {
            let ((x0, y0), (x1, y1)) = (at(&p[0]), at(&p[1]));
            x0 * y1 - x1 * y0
        })
        .sum::<f64>()
        .abs()
        / 2.;
    let polygon =
        (3..=5).contains(&t.corners) && a.length <= 4.2 * extent && area >= 0.3 * a.w() * a.h();
    let (cx, cy) = (a.x(), a.y());
    let radii: Vec<f64> = stroke
        .points
        .iter()
        .map(|p| (p.x as f64 - cx).hypot(p.y as f64 - cy))
        .collect();
    let (lo, hi) = radii
        .iter()
        .fold((f64::INFINITY, 0f64), |(l, u), &r| (l.min(r), u.max(r)));
    let circle = hi > 0. && lo >= 0.8 * hi && t.cusps == 0;
    polygon || circle
}

/// Two long straight strokes, one along each axis, written one after the
/// other and crossing near an end of each: coordinate axes.
fn axes(g: &Graph, i: usize, j: usize) -> bool {
    let h = g.height;
    let (a, b) = (g.nodes[i], g.nodes[j]);
    let (bar, stem) = if a.w() > a.h() { (a, b) } else { (b, a) };
    straight(bar)
        && straight(stem)
        && bar.w() >= 2. * h
        && stem.h() >= 2. * h
        && bar.h() <= 0.2 * bar.w()
        && stem.w() <= 0.2 * stem.h()
        && (stem.x() - bar.left)
            .abs()
            .min((stem.x() - bar.right).abs())
            <= 0.25 * bar.w()
        && (bar.y() - stem.top)
            .abs()
            .min((bar.y() - stem.bottom).abs())
            <= 0.25 * stem.h()
        && apart(bounds(bar), bounds(stem)) == 0.
}

/// Grow drawings into whole diagrams (#322): small closed shapes and pairs
/// of axes seed a drawing; straight strokes spanning a member (the lines of
/// a table, the height of a triangle), arrows within reach of a member and
/// smooth curves inside a member join it; drawings that touch merge.
/// Maths seeds come later, so an arrow head is not read as `>`.
pub(super) fn diagrams(
    ink: &[Stroke],
    g: &Graph,
    taken: &mut [bool],
    drawings: &mut Vec<Vec<u32>>,
) {
    let h = g.height;
    let n = g.nodes.len();
    let free = |taken: &[bool], i: usize| !taken[i] && ink[i].points.len() >= 2;
    for i in 0..n {
        if free(taken, i) && closed_shape(g.nodes[i], &ink[i], h, 1.3) {
            taken[i] = true;
            drawings.push(vec![i as u32]);
        }
    }
    for i in 1..n {
        if free(taken, i - 1) && free(taken, i) && axes(g, i - 1, i) {
            taken[i - 1] = true;
            taken[i] = true;
            drawings.push(vec![i as u32 - 1, i as u32]);
        }
    }
    if drawings.is_empty() {
        return;
    }
    // Members join the first drawing that accepts them, until no change.
    let mut boxes: Vec<Bounds> = drawings
        .iter()
        .map(|d| {
            d.iter()
                .map(|&i| bounds(g.nodes[i as usize]))
                .reduce(union)
                .unwrap()
        })
        .collect();
    let mut changed = true;
    while changed {
        changed = false;
        for i in 0..n {
            if !free(taken, i) {
                continue;
            }
            let a = g.nodes[i];
            let b = bounds(a);
            let target = boxes.iter().position(|&d| {
                let (dw, dh) = (d.2 - d.0, d.3 - d.1);
                let inside = apart(b, d) == 0.
                    && b.0 >= d.0 - 0.2 * h
                    && b.2 <= d.2 + 0.2 * h
                    && b.1 >= d.1 - 0.2 * h
                    && b.3 <= d.3 + 0.2 * h;
                // A line across the whole member.
                let spans = straight(a)
                    && inside
                    && (a.w() >= 0.8 * dw || a.h() >= 0.8 * dh)
                    && a.chord >= 0.6 * h;
                // A smooth curve drawn inside the member, such as a graph. A
                // few bends are allowed on a long curve, never on a short one: a
                // zigzag letter inside a box stays a label.
                let curve = inside && {
                    let extent = a.w().max(a.h());
                    let t = turns(&ink[i].points, 0.2 * h);
                    t.cusps == 0
                        && extent >= 1.5 * h
                        && (t.corners == 0 || (t.corners <= 2 && extent >= 2. * h))
                };
                // A smaller shape next to a member: the circle after an arrow.
                let shape = apart(b, d) <= 0.4 * h && closed_shape(a, &ink[i], h, 1.);
                spans || curve || shape
            });
            // An arrow near a member: a straight shaft and the head after it.
            let arrow = (i + 1 < n && free(taken, i + 1))
                .then(|| {
                    let head = bounds(g.nodes[i + 1]);
                    let s = g.nodes[i];
                    let near = |d: &Bounds| apart(union(b, head), *d) <= 0.4 * h;
                    (straight(s) && s.chord >= 0.6 * h && near_arrow(g, ink, i, i + 1))
                        .then(|| boxes.iter().position(near))
                        .flatten()
                })
                .flatten();
            if let Some(k) = arrow {
                for j in [i, i + 1] {
                    taken[j] = true;
                    drawings[k].push(j as u32);
                    boxes[k] = union(boxes[k], bounds(g.nodes[j]));
                }
                changed = true;
            } else if let Some(k) = target {
                taken[i] = true;
                drawings[k].push(i as u32);
                boxes[k] = union(boxes[k], b);
                changed = true;
            }
        }
    }
    // Merge drawings whose boxes touch.
    let mut k = 0;
    while k < drawings.len() {
        let mut merged = false;
        for m in k + 1..drawings.len() {
            if apart(boxes[k], boxes[m]) <= 0.4 * h {
                let other = drawings.remove(m);
                let other_box = boxes.remove(m);
                drawings[k].extend(other);
                boxes[k] = union(boxes[k], other_box);
                merged = true;
                break;
            }
        }
        if !merged {
            drawings[k].sort_unstable();
            k += 1;
        }
    }
    // A small shape alone is a symbol (a zero, a delta), not a diagram.
    drawings.retain(|d| {
        let lone = match d[..] {
            [i] => {
                let (a, i) = (g.nodes[i as usize], i as usize);
                a.w().max(a.h()) < LONE * h && closed_shape(a, &ink[i], h, 1.3)
            }
            _ => false,
        };
        if lone {
            taken[d[0] as usize] = false;
        }
        !lone
    });
}

/// Extent, in x-heights, of a closed shape that is a drawing on its own.
const LONE: f64 = 1.8;

// The head test of `two_stroke_arrow` without its length limit: the shaft
// is short when it joins two parts of a diagram.
fn near_arrow(g: &Graph, ink: &[Stroke], shaft: usize, head: usize) -> bool {
    let (s, k) = (g.nodes[shaft], g.nodes[head]);
    let size = k.w().max(k.h());
    size <= 0.6 * s.chord && head_at_end(g, ink, shaft, head)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(xy: &[(f32, f32)]) -> Stroke {
        let mut points = Vec::new();
        for pair in xy.windows(2) {
            let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
            for k in 0..6 {
                let s = k as f32 / 6.;
                points.push(Point::new(x0 + s * (x1 - x0), y0 + s * (y1 - y0)));
            }
        }
        let &(x, y) = xy.last().unwrap();
        points.push(Point::new(x, y));
        Stroke { points }
    }

    fn node(s: &Stroke) -> Node {
        Node::new(s).unwrap()
    }

    #[test]
    fn an_arrow_head_needs_sharp_turns_at_the_end() {
        let arrow_ink = stroke(&[(0., 0.), (8., 24.), (5., 23.), (8., 24.), (8.2, 20.8)]);
        assert!(arrow(node(&arrow_ink), &arrow_ink, 10.));
        // The same head at the start, or a plain line, is not an arrow.
        let reversed = stroke(&[(8.2, 20.8), (8., 24.), (5., 23.), (8., 24.), (16., 48.)]);
        assert!(!arrow(node(&reversed), &reversed, 10.));
        let line = stroke(&[(0., 0.), (8., 24.)]);
        assert!(!arrow(node(&line), &line, 10.));
    }

    #[test]
    fn an_arc_is_open_but_a_radical_has_a_corner() {
        let arc: Vec<_> = (0..=24)
            .map(|k| {
                let a = std::f32::consts::PI * k as f32 / 24.;
                (15. - 15. * a.cos(), -9. * a.sin())
            })
            .collect();
        let arc = stroke(&arc);
        assert!(open_curve(node(&arc), &arc, 10.));
        let radical = stroke(&[(0., 6.), (3., 4.), (6., 14.), (10., -2.), (40., -2.)]);
        assert!(!open_curve(node(&radical), &radical, 10.));
    }

    #[test]
    fn a_triangle_is_a_closed_shape_but_an_eight_is_not() {
        let triangle = stroke(&[(5., 10.), (10., 0.), (20., 20.), (0., 20.), (4.5, 11.)]);
        assert!(closed_shape(node(&triangle), &triangle, 10., 1.3));
        // Two lobes turning opposite ways, with corners at the crossing.
        let eight = stroke(&[(0., 0.), (20., 20.), (0., 20.), (20., 0.), (0.5, 0.)]);
        assert!(!closed_shape(node(&eight), &eight, 10., 1.3));
    }
}
