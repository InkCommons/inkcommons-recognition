//! Test-time augmentation for one line: read the ink as written and under
//! small geometric variants, pool their candidates and keep the text that
//! is most likely over all readings (exploration report of 2026-12-19,
//! pull request #225).
//!
//! Each variant costs one more encoding and beam search: with
//! [`Augment::DEFAULT`] a line takes about five times as long.
//!
//! This is the one implementation of TTA. The evaluation kit (`inkrec
//! --tta`), the WebAssembly package and the C interface all call it, so
//! measured and shipped readings cannot drift (ADR 0053).

use super::{CtcRecognizer, EncodedLine};
use crate::decode::BeamOptions;
use crate::{Error, Ink, Options, Recognition};

/// Candidates kept per reading and pooled by [`Tta`] (`--tta-pool`
/// default, exploration report of 2026-12-19).
pub const TTA_POOL: usize = 4;

/// The test-time augmentation presets of the product (ADR 0053): how many
/// readings of a line are pooled, the plain one included. Only for the
/// final reading of a line, never for live previews.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize),
    serde(try_from = "TtaRequest")
)]
pub enum Tta {
    /// One plain reading.
    #[default]
    Off,
    /// The plain reading and the two shears of [`Augment::DEFAULT`].
    Three,
    /// The plain reading and all four variants of [`Augment::DEFAULT`]
    /// (`inkrec --tta default`, the M2.11 decoding arm).
    Five,
}

impl Tta {
    /// The variants of [`Tta::Three`]: shears alone came closest to all
    /// four variants in the exploration of 2026-12-19 (60 and 59 errors
    /// on its real multi-line dev, against 64 for stretches alone).
    pub const SHEARS: [Augment; 2] = [Augment::Shear(0.15), Augment::Shear(-0.15)];

    /// Variants read in addition to the plain ink, in reading order.
    pub fn variants(self) -> &'static [Augment] {
        match self {
            Tta::Off => &[],
            Tta::Three => &Self::SHEARS,
            Tta::Five => &Augment::DEFAULT,
        }
    }

    /// Readings per line, the plain one included: 1, 3 or 5.
    pub fn readings(self) -> usize {
        1 + self.variants().len()
    }

    /// The preset with this many readings.
    pub fn from_readings(readings: usize) -> Option<Self> {
        match readings {
            1 => Some(Tta::Off),
            3 => Some(Tta::Three),
            5 => Some(Tta::Five),
            _ => None,
        }
    }
}

/// `{"variants": 1 | 3 | 5}` in requests.
#[cfg(feature = "serde")]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct TtaRequest {
    variants: usize,
}

#[cfg(feature = "serde")]
impl TryFrom<TtaRequest> for Tta {
    type Error = &'static str;

    fn try_from(request: TtaRequest) -> Result<Self, Self::Error> {
        Tta::from_readings(request.variants).ok_or("tta.variants must be 1, 3 or 5")
    }
}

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

    /// Parse `default`, a product preset `5` or `3` (the variants of
    /// [`Tta::Five`] and [`Tta::Three`]), or a comma-separated list of
    /// `stretch:F` and `shear:F`, for example `stretch:1.15,shear:-0.15`.
    pub fn parse_list(spec: &str) -> Result<Vec<Augment>, &'static str> {
        match spec {
            "default" | "5" => return Ok(Tta::Five.variants().to_vec()),
            "3" => return Ok(Tta::Three.variants().to_vec()),
            _ => {}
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
    /// [`CtcRecognizer::recognize_with_beam`] with a product TTA preset:
    /// [`CtcRecognizer::recognize_augmented`] with [`Tta::variants`] and
    /// [`TTA_POOL`]. [`Tta::Off`] is the plain reading.
    pub fn recognize_tta(
        &self,
        ink: &Ink,
        options: &Options,
        beam: BeamOptions<'_>,
        tta: Tta,
    ) -> Result<Recognition, Error> {
        self.recognize_augmented(ink, options, beam, tta.variants(), TTA_POOL)
    }

    /// [`CtcRecognizer::recognize_with_beam`] with test-time augmentation.
    ///
    /// The ink and each variant are read with up to `pool` candidates. Every
    /// text found is scored by its mean CTC log likelihood over all readings
    /// plus the language terms of `beam` for the request's output type, and
    /// the best text comes first. Candidates (spans, confidence) are those of
    /// the reading that proposed the text, the plain reading first; at most
    /// `options.max_candidates` are returned. The first candidate takes at
    /// least the top score of that reading, so scores never increase.
    /// Without variants this is [`CtcRecognizer::recognize_with_beam`].
    pub fn recognize_augmented(
        &self,
        ink: &Ink,
        options: &Options,
        beam: BeamOptions<'_>,
        variants: &[Augment],
        pool: usize,
    ) -> Result<Recognition, Error> {
        self.augmented(ink, options, beam, variants, pool, None)
    }

    /// [`CtcRecognizer::recognize_augmented`], with the plain reading's
    /// encoding when a session already holds it for the same ink and
    /// options. Encoding is deterministic, so the result is the same.
    pub(super) fn augmented(
        &self,
        ink: &Ink,
        options: &Options,
        beam: BeamOptions<'_>,
        variants: &[Augment],
        pool: usize,
        plain: Option<EncodedLine<'_>>,
    ) -> Result<Recognition, Error> {
        if variants.is_empty() || options.max_candidates == 0 {
            return match plain {
                Some(line) => line.decode(ink, beam),
                None => self.recognize_with_beam(ink, options, beam),
            };
        }
        let many = Options {
            max_candidates: pool.max(1),
            ..options.clone()
        };
        let mut readings = Vec::with_capacity(variants.len() + 1);
        let mut log_probs = Vec::with_capacity(variants.len() + 1);
        let inks: Vec<Ink> = variants.iter().map(|v| v.apply(ink)).collect();
        let mut plain = plain.map(|mut line| {
            line.max_candidates = many.max_candidates;
            line
        });
        for v in std::iter::once(ink).chain(&inks) {
            let encoded = match plain.take() {
                Some(line) => line,
                None => self.encode(v, &many)?,
            };
            // A variant keeps every stroke and point of the ink, so its spans
            // index the ink exactly as those of a plain reading do.
            readings.push(encoded.decode(v, beam)?);
            log_probs.push(encoded.log_probs);
        }
        let language = BeamOptions {
            output_type: options.output_type,
            ..beam
        };
        let mut best: Option<(f64, &str)> = None;
        // A few candidates per reading: a list is enough to skip repeats.
        let mut seen: Vec<&str> = Vec::new();
        for text in readings
            .iter()
            .flat_map(|r| r.candidates.iter().map(|c| c.text.as_str()))
        {
            if seen.contains(&text) {
                continue;
            }
            seen.push(text);
            let mut optical = 0.0;
            for lp in &log_probs {
                optical += self
                    .alphabet
                    .ctc_score(lp, text)
                    .map_err(|e| Error::Backend(e.into()))?;
            }
            let score = optical / log_probs.len() as f64 + language.score_parts(text).total();
            if best.as_ref().is_none_or(|b| score > b.0) {
                best = Some((score, text));
            }
        }
        let Some(text) = best.map(|(_, text)| text.to_owned()) else {
            let mut out = readings.swap_remove(0);
            out.candidates.truncate(options.max_candidates);
            return Ok(out);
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
        let top = out.candidates[0].score;
        let mut chosen = out.candidates.remove(k);
        // Result v1 scores are non-increasing.
        chosen.score = chosen.score.max(top);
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
    fn presets_are_subsets_of_the_evaluation_default() {
        assert!(Tta::Off.variants().is_empty());
        assert_eq!(Tta::Five.variants(), Augment::DEFAULT);
        assert!(Tta::Three
            .variants()
            .iter()
            .all(|v| Augment::DEFAULT.contains(v)));
        for (n, tta) in [(1, Tta::Off), (3, Tta::Three), (5, Tta::Five)] {
            assert_eq!(tta.readings(), n);
            assert_eq!(Tta::from_readings(n), Some(tta));
        }
        for n in [0, 2, 4, 6] {
            assert_eq!(Tta::from_readings(n), None);
        }
        assert_eq!(Tta::default(), Tta::Off);
    }

    #[test]
    fn lists_parse() {
        assert_eq!(Augment::parse_list("default").unwrap(), Augment::DEFAULT);
        assert_eq!(Augment::parse_list("5").unwrap(), Augment::DEFAULT);
        assert_eq!(Augment::parse_list("3").unwrap(), Tta::SHEARS);
        assert_eq!(
            Augment::parse_list("stretch:1.3,shear:-0.1").unwrap(),
            [Augment::Stretch(1.3), Augment::Shear(-0.1)]
        );
        for bad in ["", "stretch", "stretch:0", "skew:1", "shear:x", "shear:inf"] {
            assert!(Augment::parse_list(bad).is_err(), "{bad}");
        }
    }
}
