//! Scoring only. Match to the actual projected writer, including late marks.
use inkcommons_recognizer::{Ink, Point, Span};
use serde::Serialize;

fn squared(a: Point, b: Point) -> f32 {
    (a.x - b.x).powi(2) + (a.y - b.y).powi(2)
}

// Unweighted sample means in each direction. Keep both sides to expose
// the difference between missing ink and tracing background clutter.
pub fn chamfer(a: &Ink, b: &Ink) -> f64 {
    let source = a.strokes.iter().flat_map(|s| &s.points);
    let target: Vec<_> = b.strokes.iter().flat_map(|s| &s.points).copied().collect();
    let nearest = |&p: &Point| {
        let d = target
            .iter()
            .map(|&q| squared(p, q))
            .fold(f32::INFINITY, f32::min);
        f64::from(d.sqrt())
    };
    source.map(nearest).sum::<f64>() / a.point_count() as f64
}

const N: usize = 32;

fn sample(points: &[Point]) -> [Point; N] {
    let length = |w: &[Point]| squared(w[0], w[1]).sqrt();
    let step = points.windows(2).map(length).sum::<f32>() / (N - 1) as f32;
    let mut out = [*points.last().unwrap(); N];
    let mut i = 0;
    let mut start = 0.;
    for w in points.windows(2) {
        let d = length(w);
        while d > 0. && i < N - 1 && i as f32 * step <= start + d {
            let t = (i as f32 * step - start) / d;
            out[i] = Point::new(
                w[0].x + t * (w[1].x - w[0].x),
                w[0].y + t * (w[1].y - w[0].y),
            );
            i += 1;
        }
        start += d;
    }
    out
}

fn dtw(a: &[Point; N], b: &[Point; N]) -> f32 {
    let mut row = [f32::INFINITY; N + 1];
    row[0] = 0.;
    for &p in a {
        let mut diagonal = row[0];
        row[0] = f32::INFINITY;
        for (i, &q) in b.iter().enumerate() {
            let above = row[i + 1];
            row[i + 1] = squared(p, q).sqrt() + above.min(row[i]).min(diagonal);
            diagonal = above;
        }
    }
    row[N] / N as f32
}

// Each sample votes for its closest recovered point within two pixels.
// A strict majority identifies at most one path. Return the interval it
// covers in inferred capture order, without flipping or reordering it.
fn locate(ink: &Ink, reference: &[Point; N]) -> Option<(usize, usize, usize)> {
    let mut votes = vec![(0, usize::MAX, 0); ink.strokes.len()];
    for &p in reference {
        let mut best = 4.;
        let mut hit = None;
        for (id, s) in ink.strokes.iter().enumerate() {
            for (i, &q) in s.points.iter().enumerate() {
                let d = squared(p, q);
                if d < best {
                    best = d;
                    hit = Some((id, i));
                } else if d == best {
                    hit = None;
                }
            }
        }
        if let Some((id, i)) = hit {
            let (n, lo, hi) = &mut votes[id];
            *n += 1;
            *lo = (*lo).min(i);
            *hi = (*hi).max(i);
        }
    }
    votes
        .into_iter()
        .enumerate()
        .find(|(_, v)| v.0 > N / 2)
        .map(|(id, (_, lo, hi))| (id, lo, hi))
}

#[derive(Default, Serialize, Debug)]
pub struct Motion {
    pub multi: usize,
    pub ordered: usize,
    pub order_decided: usize,
    pub moving: usize,
    pub forward: usize,
    pub direction_decided: usize,
}

pub fn motion(ink: &Ink, truth: &Ink, spans: &[Span]) -> Motion {
    let mut m = Motion::default();
    for span in spans {
        let mut ranges = span.ink.clone();
        ranges.sort_by_key(|r| (r.stroke, r.start));
        let mut ids = Vec::new();
        for r in &ranges {
            let path = &truth.strokes[r.stroke as usize].points[r.start as usize..r.end as usize];
            let a = sample(path);
            let moving = a.iter().any(|&p| squared(a[0], p) >= 4.);
            m.moving += usize::from(moving);
            let Some((id, lo, hi)) = locate(ink, &a) else {
                continue;
            };
            ids.push(id);
            if moving && lo < hi {
                let mut b = sample(&ink.strokes[id].points[lo..=hi]);
                let forward = dtw(&a, &b);
                b.reverse();
                let reverse = dtw(&a, &b);
                if (forward - reverse).abs() > 0.5 {
                    m.direction_decided += 1;
                    m.forward += usize::from(forward < reverse);
                }
            }
        }
        if ranges.len() >= 2 {
            m.multi += 1;
            if ids.len() == ranges.len()
                && ids.iter().enumerate().all(|(i, id)| !ids[..i].contains(id))
            {
                m.order_decided += 1;
                m.ordered += usize::from(ids.windows(2).all(|p| p[0] < p[1]));
            }
        }
    }
    m
}

#[test]
fn separate_shape_order_and_direction() {
    use inkcommons_recognizer::{InkRange, SpanKind, Stroke};
    let line = |y| Stroke {
        points: (0..12).map(|x| Point::new(x as f32, y)).collect(),
    };
    let truth = Ink {
        strokes: vec![line(0.), line(5.)],
    };
    let spans = [Span {
        kind: SpanKind::Character,
        chars: 0..1,
        ink: (0..2)
            .map(|stroke| InkRange {
                stroke,
                start: 0,
                end: 12,
            })
            .collect(),
    }];
    let m = motion(&truth, &truth, &spans);
    assert_eq!((m.ordered, m.forward), (1, 2));
    let mut inferred = truth.clone();
    inferred.strokes[0].points.reverse();
    inferred.strokes.reverse();
    assert_eq!(chamfer(&inferred, &truth), 0.);
    let m = motion(&inferred, &truth, &spans);
    assert_eq!(
        (m.order_decided, m.ordered, m.direction_decided, m.forward),
        (1, 0, 2, 1)
    );
    inferred.strokes.pop();
    let m = motion(&inferred, &truth, &spans);
    assert_eq!((m.order_decided, m.direction_decided), (0, 1));
    assert_eq!(chamfer(&truth, &inferred), 2.5);
}
