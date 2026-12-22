//! Test-time augmentation for one line: read the ink as written and under
//! small geometric variants, pool their candidates and keep the text that
//! is most likely over all readings (exploration report of 2026-12-19,
//! pull request #225).
//!
//! Each variant costs one more encoding and beam search: with
//! [`Augment::DEFAULT`] a line takes about five times as long.

use super::CtcRecognizer;
use crate::decode::BeamOptions;
use crate::{Error, Ink, Options, Recognition};

/// A geometric variant of a line's ink, about the centroid of its points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Augment {
    /// Horizontal stretch by this factor.
    Stretch(f32),
    /// Horizontal shear: `x += k (y - y_centroid)`.
    Shear(f32),
}

impl Augment {
    /// Two stretches and two shears, the setting of the 2026-12-19 report.
    pub const DEFAULT: [Augment; 4] = [
        Augment::Stretch(1.15),
        Augment::Stretch(0.87),
        Augment::Shear(0.15),
        Augment::Shear(-0.15),
    ];

    /// Parse `default` or a comma-separated list of `stretch:F` and
    /// `shear:F`, for example `stretch:1.15,shear:-0.15`.
    pub fn parse_list(spec: &str) -> Result<Vec<Augment>, &'static str> {
        if spec == "default" {
            return Ok(Self::DEFAULT.to_vec());
        }
        spec.split(',')
            .map(|item| {
                let (kind, value) = item.split_once(':').ok_or("expected KIND:VALUE")?;
                let value: f32 = value.parse().map_err(|_| "invalid augmentation value")?;
                if !value.is_finite() {
                    return Err("invalid augmentation value");
                }
                match kind {
                    "stretch" if value > 0.0 => Ok(Augment::Stretch(value)),
                    "shear" => Ok(Augment::Shear(value)),
                    _ => Err("expected stretch:F (F > 0) or shear:F"),
                }
            })
            .collect()
    }

    /// A copy of `ink` with every point moved; stroke and point counts and
    /// times are unchanged, so spans of a reading index the original ink.
    pub fn apply(self, ink: &Ink) -> Ink {
        let (mut cx, mut cy, mut n) = (0f64, 0f64, 0f64);
        for p in ink.strokes.iter().flat_map(|s| &s.points) {
            cx += f64::from(p.x);
            cy += f64::from(p.y);
            n += 1.;
        }
        let (cx, cy) = ((cx / n.max(1.)) as f32, (cy / n.max(1.)) as f32);
        let mut out = ink.clone();
        for p in out.strokes.iter_mut().flat_map(|s| &mut s.points) {
            p.x = match self {
                Augment::Stretch(k) => cx + k * (p.x - cx),
                Augment::Shear(k) => p.x + k * (p.y - cy),
            };
        }
        out
    }
}

impl CtcRecognizer {
    /// [`CtcRecognizer::recognize_with_beam`] with test-time augmentation.
    ///
    /// The ink and each variant are read with up to `pool` candidates. Every
    /// text found is scored by its mean CTC log likelihood over all readings
    /// plus the language terms of `beam` for the request's output type, and
    /// the best text comes first. Candidates (spans, confidence) are those of
    /// the reading that proposed the text, the plain reading first; at most
    /// `options.max_candidates` are returned. Without variants this is
    /// [`CtcRecognizer::recognize_with_beam`].
    pub fn recognize_augmented(
        &self,
        ink: &Ink,
        options: &Options,
        beam: BeamOptions<'_>,
        variants: &[Augment],
        pool: usize,
    ) -> Result<Recognition, Error> {
        if variants.is_empty() || options.max_candidates == 0 {
            return self.recognize_with_beam(ink, options, beam);
        }
        let many = Options {
            max_candidates: pool.max(1),
            ..options.clone()
        };
        let mut readings = Vec::with_capacity(variants.len() + 1);
        let mut log_probs = Vec::with_capacity(variants.len() + 1);
        let inks: Vec<Ink> = std::iter::once(ink.clone())
            .chain(variants.iter().map(|v| v.apply(ink)))
            .collect();
        for v in &inks {
            let encoded = self.encode(v, &many)?;
            let reading = encoded.decode(v, beam)?;
            // Spans of a variant index the same strokes and points.
            reading
                .validate_for(ink)
                .map_err(|e| Error::Backend(e.into()))?;
            readings.push(reading);
            log_probs.push(encoded.log_probs);
        }
        let language = BeamOptions {
            output_type: options.output_type,
            ..beam
        };
        let mut best: Option<(f64, String)> = None;
        let mut seen = std::collections::BTreeSet::new();
        for text in readings
            .iter()
            .flat_map(|r| r.candidates.iter().map(|c| c.text.clone()))
        {
            if !seen.insert(text.clone()) {
                continue;
            }
            let mut optical = 0.0;
            for lp in &log_probs {
                optical += self
                    .alphabet
                    .ctc_score(lp, &text)
                    .map_err(|e| Error::Backend(e.into()))?;
            }
            let score = optical / log_probs.len() as f64 + language.score_parts(&text).total();
            if best.as_ref().is_none_or(|b| score > b.0) {
                best = Some((score, text));
            }
        }
        let Some((_, text)) = best else {
            return Ok(readings.swap_remove(0));
        };
        let at = readings
            .iter()
            .position(|r| r.candidates.iter().any(|c| c.text == text))
            .expect("a reading proposed the text");
        let mut out = readings.swap_remove(at);
        let k = out
            .candidates
            .iter()
            .position(|c| c.text == text)
            .expect("the reading has the text");
        let chosen = out.candidates.remove(k);
        out.candidates.insert(0, chosen);
        out.candidates.truncate(options.max_candidates);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Point, Stroke};

    #[test]
    fn variants_move_points_about_the_centroid_and_keep_counts() {
        let ink = Ink {
            strokes: vec![Stroke {
                points: vec![Point::new(0., 0.), Point::new(2., 2.)],
            }],
        };
        let s = Augment::Stretch(2.).apply(&ink);
        assert_eq!(
            (s.strokes[0].points[0].x, s.strokes[0].points[1].x),
            (-1., 3.)
        );
        let h = Augment::Shear(0.5).apply(&ink);
        assert_eq!(
            (h.strokes[0].points[0].x, h.strokes[0].points[1].x),
            (-0.5, 2.5)
        );
        assert_eq!(h.strokes[0].points[1].y, 2.);
        assert_eq!(h.point_count(), ink.point_count());
    }

    #[test]
    fn lists_parse() {
        assert_eq!(Augment::parse_list("default").unwrap(), Augment::DEFAULT);
        assert_eq!(
            Augment::parse_list("stretch:1.3,shear:-0.1").unwrap(),
            [Augment::Stretch(1.3), Augment::Shear(-0.1)]
        );
        for bad in ["", "stretch", "stretch:0", "skew:1", "shear:x", "shear:inf"] {
            assert!(Augment::parse_list(bad).is_err(), "{bad}");
        }
    }
}
