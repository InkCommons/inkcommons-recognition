use super::raster::View;
use fastrand::Rng;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Ruling {
    Seyes,
    Lined,
    #[serde(alias = "large-squares")]
    Squared,
    SmallSquares,
    Plain,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Capture {
    Clean,
    Scan,
    Photo,
}

#[derive(Serialize)]
pub struct Paper {
    ruling: Ruling,
    capture: Capture,
    pub rotation_deg: f64,
    pub perspective: [f64; 2],
    pub pen_width: f64,
    ink: [u8; 3],
    stock: [u8; 3],
    grain: f64,
    noise: f64,
    blur_passes: usize,
    banding: f64,
    lighting: [f64; 2],
    vignette: f64,
}

impl Paper {
    pub fn sample(ruling: Option<Ruling>, capture: Option<Capture>, rng: &mut Rng) -> Self {
        use Ruling::*;
        // Draw both defaults even when overridden, so changing one option
        // does not change the writer, pen, stock or camera pose.
        let ruling = ruling.unwrap_or(
            rng.choice([Seyes, Lined, Squared, SmallSquares, Plain])
                .unwrap(),
        );
        let capture = capture.unwrap_or(
            rng.choice([Capture::Clean, Capture::Scan, Capture::Photo])
                .unwrap(),
        );
        let (rotation, tilt, noise, blur_passes, banding, light, vignette) = match capture {
            Capture::Clean => (0., 0., 0., 0, 0., 0., 0.),
            Capture::Scan => (1., 0., 4., 1, 2., 0., 0.),
            Capture::Photo => (5., 0.16, 9., 2, 0., 0.18, 0.09),
        };
        let mut signed = || rng.f64() * 2. - 1.;
        Self {
            ruling,
            capture,
            rotation_deg: rotation * signed(),
            perspective: [tilt * signed(), tilt * signed()],
            lighting: [light * signed(), light * signed()],
            vignette,
            blur_passes,
            banding,
            noise: noise * (0.75 + 0.25 * signed()),
            grain: 3. + 1.5 * signed(),
            pen_width: 2.6 + 0.7 * signed(),
            ink: rng
                .choice([
                    [25, 32, 49],
                    [29, 55, 147],
                    [47, 42, 110],
                    [20, 79, 79],
                    [37, 32, 31],
                ])
                .unwrap(),
            stock: rng
                .choice([[249, 248, 244], [248, 244, 227], [241, 246, 250]])
                .unwrap(),
        }
    }

    pub fn expose(&self, view: &View, mask: &[u8], rng: &mut Rng) -> Vec<u8> {
        let mut pixels = Vec::with_capacity(mask.len() * 3);
        for j in 0..view.height {
            let stripe = self.banding * (2. * rng.f64() - 1.);
            let v = (j as f64 + 0.5) * 2. / view.height as f64 - 1.;
            for i in 0..view.width {
                let u = (i as f64 + 0.5) * 2. / view.width as f64 - 1.;
                let [x, y] = view.inverse([i as f64 + 0.5, j as f64 + 0.5]);
                let (rule, colour) = self
                    .ruling
                    .guide(x - super::MARGIN, y - super::FIRST_BASELINE);
                let grain = self.grain * (2. * rng.f64() - 1.);
                let alpha = f64::from(mask[j * view.width + i]) / 255.;
                let gain = 1. + u * self.lighting[0] + v * self.lighting[1]
                    - self.vignette * (u * u + v * v);
                for (k, c) in colour.into_iter().enumerate() {
                    let paper =
                        (1. - rule) * f64::from(self.stock[k]) + rule * f64::from(c) + grain;
                    let value = (1. - alpha) * paper + alpha * f64::from(self.ink[k]);
                    pixels.push((gain * value + stripe).round() as u8);
                }
            }
        }
        // Separable binomial blur, followed by independent sensor noise.
        if self.blur_passes > 0 {
            let mut tmp = vec![0; pixels.len()];
            for _ in 0..self.blur_passes {
                for (src, dst) in pixels
                    .chunks_exact(3 * view.width)
                    .zip(tmp.chunks_exact_mut(3 * view.width))
                {
                    blur(src, dst, 3);
                }
                blur(&tmp, &mut pixels, 3 * view.width);
            }
            for p in &mut pixels {
                *p = (f64::from(*p) + self.noise * (2. * rng.f64() - 1.)).round() as u8;
            }
        }
        pixels
    }
}

fn blur(src: &[u8], dst: &mut [u8], step: usize) {
    for (i, p) in dst.iter_mut().enumerate() {
        let a = if i < step { src[i] } else { src[i - step] };
        let b = src.get(i + step).copied().unwrap_or(src[i]);
        *p = ((u16::from(a) + 2 * u16::from(src[i]) + u16::from(b) + 2) / 4) as u8;
    }
}

impl Ruling {
    fn guide(self, x: f64, y: f64) -> (f64, [u8; 3]) {
        let line = |v: f64, pitch: f64| (1. - (v - pitch * (v / pitch).round()).abs()).max(0.);
        let major = line(y, 50.);
        let opacity = match self {
            Self::Plain => 0.,
            Self::Lined => 0.53 * major,
            Self::Squared => 0.42 * major.max(line(x, 50.)),
            Self::SmallSquares => 0.36 * line(y, 25.).max(line(x, 25.)),
            Self::Seyes => {
                if x.abs() < 1.25 {
                    return (0.72 * (1.25 - x.abs()), [208, 98, 122]);
                }
                (0.78 * major)
                    .max(0.38 * line(y, 12.5))
                    .max(0.45 * line(x, 50.))
            }
        };
        (opacity, [101, 132, 203])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn changing_ruling_and_capture_preserves_pen_and_produces_distinct_pixels() {
        let view = View::new([64., 80.], 0., [0.; 2]);
        let mask = vec![0; view.width * view.height];
        let mut renders = BTreeSet::new();
        let mut pen = None;
        for ruling in [
            Ruling::Plain,
            Ruling::Lined,
            Ruling::Seyes,
            Ruling::Squared,
            Ruling::SmallSquares,
        ] {
            for capture in [Capture::Clean, Capture::Scan, Capture::Photo] {
                let mut rng = Rng::with_seed(11);
                let paper = Paper::sample(Some(ruling), Some(capture), &mut rng);
                let settings = (paper.ink, paper.pen_width, paper.stock);
                assert_eq!(*pen.get_or_insert(settings), settings);
                assert!(renders.insert(paper.expose(&view, &mask, &mut rng)));
            }
        }
        let major = Ruling::Seyes.guide(10., 0.).0;
        for sub in [12.5, 25., 37.5] {
            let guide = Ruling::Seyes.guide(10., sub).0;
            assert!(guide > 0. && guide < major);
        }
    }
}
