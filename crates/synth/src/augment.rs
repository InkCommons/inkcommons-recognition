use crate::config::Augmentation;
use fastrand::Rng;
use inkcommons_cursive::PenPoint;

/// Work only on freshly laid out points. Keep both ends of each contiguous
/// character run and never interpolate across a pen lift or a change of label.
pub fn augment(
    mut points: Vec<PenPoint>,
    size: f64,
    a: &Augmentation<f64>,
    rng: &mut Rng,
) -> Vec<PenPoint> {
    let duration = points.last().unwrap().time_ms;
    if duration > 0.0 {
        for p in &mut points {
            p.time_ms += a.time_warp * p.time_ms * (1.0 - p.time_ms / duration);
        }
    }
    let mut out = Vec::new();
    for run in points.chunk_by(|p, q| q.pen_down != 0 && p.letter == q.letter) {
        let first = run[0];
        out.push(first);
        if run.len() == 1 {
            continue;
        }
        let last = run[run.len() - 1];
        let elapsed = last.time_ms - first.time_ms;
        let steps = (elapsed * a.rate_hz / 1000.0).round() as usize;
        let mut next = 1;
        for i in 1..steps {
            if rng.f64() < a.drop_probability {
                continue;
            }
            let t = first.time_ms + elapsed * i as f64 / steps as f64;
            while run[next].time_ms < t {
                next += 1;
            }
            let (p, q) = (run[next - 1], run[next]);
            let u = (t - p.time_ms) / (q.time_ms - p.time_ms);
            let lerp = |x: f64, y: f64| x + u * (y - x);
            out.push(PenPoint {
                x: lerp(p.x, q.x),
                y: lerp(p.y, q.y),
                time_ms: t,
                pressure: lerp(p.pressure, q.pressure),
                ..q
            });
        }
        out.push(last);
    }
    let (sin, cos) = a.rotation_deg.to_radians().sin_cos();
    let scale = size * a.scale;
    let mut noise = || (2.0 * rng.f64() - 1.0) * a.point_jitter;
    for p in &mut out {
        let x = p.x + a.shear * p.y;
        let y = p.y;
        p.x = scale * (cos * x - sin * y) + noise();
        p.y = scale * (sin * x + cos * y) + noise();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolation_and_drops_preserve_lifts_monotonic_time_and_delayed_marks() {
        let point = |time_ms, letter, pen_down| PenPoint {
            x: time_ms,
            y: 1.,
            pressure: time_ms / 100.,
            time_ms,
            letter,
            pen_down,
        };
        let points = vec![
            point(0., 0, 0),
            point(20., 0, 1),
            point(30., 1, 1),
            point(60., 1, 1),
            point(80., 1, 0),
            point(100., 0, 0),
        ];
        let mut a = Augmentation {
            rotation_deg: 0.,
            shear: 0.,
            scale: 1.,
            point_jitter: 0.,
            rate_hz: 100.,
            time_warp: 0.,
            drop_probability: 0.,
        };
        let mut rng = Rng::with_seed(5);
        let out = augment(points.clone(), 1., &a, &mut rng);
        assert_eq!(out.len(), 9);
        assert_eq!(out[1], point(10., 0, 1));
        assert_eq!(&out[7..], &points[4..]);
        a.drop_probability = 1.;
        assert_eq!(augment(points.clone(), 1., &a, &mut rng), points);
        a.time_warp = 0.5;
        a.shear = 1.;
        a.rotation_deg = 90.;
        a.scale = 2.;
        let out = augment(points, 1.5, &a, &mut rng);
        assert_eq!(out[1].time_ms, 28.);
        assert!(out.windows(2).all(|p| p[0].time_ms < p[1].time_ms));
        assert!((out[0].x + 3.).abs() < 1e-10 && (out[0].y - 3.).abs() < 1e-10);
    }
}
