use fastrand::Rng;
use inkcommons_cursive::{CursiveOptions, FrenchHand};
use serde::{Deserialize, Serialize};

pub type Bounds = [f64; 2];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub samples: usize,
    pub shard_size: usize,
    pub seed: u64,
    pub split_seed: u64,
    pub writers_per_hand: usize,
    pub word_probability: f64,
    pub prompts: Option<PromptConfig>,
    pub writer: Writer<Bounds>,
    pub augmentation: Augmentation<Bounds>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tablet: Option<Tablet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub robustness: Option<crate::robust::Robustness>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delayed: Option<crate::delayed::Delayed>,
    /// Varied writers (M2.12): a fresh styled writer per word, line or page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<crate::style::StyleConfig>,
    /// Coherence checks of every sample (crate::coherence); needs
    /// `--read-model DIR`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coherence: Option<crate::coherence::Thresholds>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PromptConfig {
    pub words: usize,
    pub lines: usize,
    pub seed: u64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Writer<T> {
    pub slant: T,
    pub size: T,
    pub speed: T,
    pub pressure: T,
    pub jitter: T,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Augmentation<T> {
    pub rotation_deg: T,
    pub shear: T,
    pub scale: T,
    pub point_jitter: T,
    pub rate_hz: T,
    pub time_warp: T,
    pub drop_probability: T,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Tablet {
    pub width: Bounds,
    pub lift_before_rounds: f64,
    pub immediate_marks: f64,
    pub elastic: Bounds,
    pub hover_ms: Bounds,
}

/// Check writer and per-sample augmentation bounds, shared by text and maths.
pub fn check_bounds(w: &Writer<Bounds>, a: &Augmentation<Bounds>) -> Result<(), String> {
    for (key, [lo, hi], allowed) in [
        ("slant", w.slant, -1.0..=1.0),
        ("size", w.size, 0.1..=10.0),
        ("speed", w.speed, 0.25..=3.0),
        ("pressure", w.pressure, 0.0..=2.0),
        ("jitter", w.jitter, 0.0..=4.0),
        ("rotation_deg", a.rotation_deg, -180.0..=180.0),
        ("shear", a.shear, -2.0..=2.0),
        ("scale", a.scale, 0.1..=10.0),
        ("point_jitter", a.point_jitter, 0.0..=1.0),
        ("rate_hz", a.rate_hz, 1.0..=1000.0),
        ("time_warp", a.time_warp, -0.99..=0.99),
        ("drop_probability", a.drop_probability, 0.0..=1.0),
    ] {
        if lo > hi || !allowed.contains(&lo) || !allowed.contains(&hi) {
            return Err(format!("{key}: expected ordered bounds within {allowed:?}"));
        }
    }
    Ok(())
}

impl Config {
    pub fn validate(&self) -> Result<(), String> {
        if self.samples == 0
            || self.shard_size == 0
            || self.writers_per_hand == 0
            || !(0.0..=1.0).contains(&self.word_probability)
        {
            return Err("need positive counts and word_probability in [0, 1]".into());
        }
        check_bounds(&self.writer, &self.augmentation)?;
        let a = &self.augmentation;
        if let Some(t) = &self.tablet {
            for (key, [lo, hi], allowed) in [
                ("width", t.width, 0.5..=2.0),
                ("elastic", t.elastic, 0.0..=0.25),
                ("hover_ms", t.hover_ms, 0.0..=1000.0),
            ] {
                if lo > hi || !allowed.contains(&lo) || !allowed.contains(&hi) {
                    return Err(format!("invalid tablet {key} bounds"));
                }
            }
            if !(0.0..=1.0).contains(&t.lift_before_rounds)
                || !(0.0..=1.0).contains(&t.immediate_marks)
                || a.drop_probability != [0.0; 2]
            {
                return Err("tablet requires probabilities in [0,1] and no dropped ticks".into());
            }
        }
        if let Some(r) = &self.robustness {
            r.validate()?;
        }
        if let Some(d) = &self.delayed {
            d.validate()?;
        }
        if let Some(s) = &self.style {
            s.validate()?;
            if self.robustness.is_some() || self.delayed.is_some() {
                return Err("style: not combined with robustness or delayed".into());
            }
        }
        if let Some(c) = &self.coherence {
            c.validate()?;
        }
        Ok(())
    }

    pub fn writer(&self, seed: u64) -> Writer<f64> {
        self.writer.draw(seed)
    }

    pub fn augmentation(&self, rng: &mut Rng) -> Augmentation<f64> {
        self.augmentation.draw(rng)
    }
}

impl Writer<Bounds> {
    /// Draw one writer's parameters from its seed.
    pub fn draw(&self, seed: u64) -> Writer<f64> {
        let w = self;
        let mut rng = Rng::with_seed(seed);
        let mut draw = |[lo, hi]: Bounds| lo + rng.f64() * (hi - lo);
        Writer {
            slant: draw(w.slant),
            size: draw(w.size),
            speed: draw(w.speed),
            pressure: draw(w.pressure),
            jitter: draw(w.jitter),
        }
    }
}

impl Augmentation<Bounds> {
    /// Draw one sample's augmentation.
    pub fn draw(&self, rng: &mut Rng) -> Augmentation<f64> {
        let a = self;
        let mut draw = |[lo, hi]: Bounds| lo + rng.f64() * (hi - lo);
        Augmentation {
            rotation_deg: draw(a.rotation_deg),
            shear: draw(a.shear),
            scale: draw(a.scale),
            point_jitter: draw(a.point_jitter),
            rate_hz: draw(a.rate_hz),
            time_warp: draw(a.time_warp),
            drop_probability: draw(a.drop_probability),
        }
    }
}

impl Writer<f64> {
    pub fn pen(&self, hand: FrenchHand) -> CursiveOptions {
        let mut pen = hand.pen();
        pen.slant = (pen.slant + self.slant).clamp(-0.5, 0.5);
        pen.speed *= self.speed;
        pen.pressure_min = (pen.pressure_min * self.pressure).min(1.0);
        pen.pressure_max = (pen.pressure_max * self.pressure).min(1.0);
        pen.variation = (pen.variation * self.jitter).min(2.0);
        pen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_invalid_counts_bounds_and_non_monotone_warp() {
        for (from, to) in [
            ("shard_size = 250", "shard_size = 0"),
            ("word_probability = 0.6", "word_probability = nan"),
            ("[75.0, 180.0]", "[180.0, 75.0]"),
            ("[-0.3, 0.3]", "[-0.3, 1.1]"),
        ] {
            let config: Config = toml::from_str(&crate::DEFAULT.replace(from, to)).unwrap();
            assert!(config.validate().is_err(), "{to}");
        }
    }
}
