//! Varied synthetic writers (M2.12): a fresh writer per line or page, drawn
//! from a population of real training writers, from a wide random prior, or
//! from a mixture of both.
//!
//! - **Population** (`population`): engine parameters drawn from the
//!   between-writer distribution of a population file
//!   ([`crate::population`]), with the letter forms and per-pair connection
//!   rates pooled over one group of at least five writers. No writer's own
//!   values are stored or drawn.
//! - **Random prior** (`random`): wide documented distributions
//!   ([`Prior`], `data/synth/m212/random.toml`) over the global style, the
//!   school hand and its forms, per-pair connection rates from print to
//!   cursive, and letter forms from the population's allograph bank when a
//!   population file is given.
//!
//! Everything is drawn from the writer seed only, so a writer is the same
//! across runs and machines. Drawing a writer consumes nothing from the
//! corpus random stream.
use std::collections::BTreeMap;

use fastrand::Rng;
use inkcommons_cursive::{
    layout_school_styled, Allograph, CursiveOptions, EForm, FrenchHand, FrenchStyle, GlobalStyle,
    Handedness, Jitter, JoinStyle, LayoutError, LeadIn, MarkSchedule, PenPoint, RForm, SForm,
    SchoolFeatures, SchoolProportions, StyleProfile, Writer, ZForm,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::Bounds;
use crate::population::Population;

/// The five school hands a random writer starts from. The other hands are
/// not school models: the engine cannot restyle them.
pub const SCHOOL_HANDS: [FrenchHand; 5] = [
    FrenchHand::Ecole,
    FrenchHand::Anglaise1900,
    FrenchHand::Traditionnelle,
    FrenchHand::Eduscol2013A,
    FrenchHand::Eduscol2013B,
];

/// Lowercase letters whose pairs get a connection rate.
const PAIRS: &str = "abcdefghijklmnopqrstuvwxyzàâäçéèêëîïôöùûüœæ";
/// Letters a print-like writer never joins after.
const PRINT_LETTERS: &str = "abcdefghijklmnopqrstuvwxyzœæ";

/// Where writers come from.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Population,
    Random,
    Mixture,
    /// One of the five school hands as the engine draws it, without any
    /// style: the reference for the school-hand guard.
    School,
}

/// The `[style]` section of an inksynth configuration.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StyleConfig {
    pub source: Source,
    /// Mixture only: probability that a writer comes from the population.
    #[serde(default)]
    pub population_share: f64,
    /// Which letter forms of the population profile a writer may use.
    #[serde(default)]
    pub letter_forms: LetterForms,
    pub prior: Prior,
}

/// Letter forms taken from the population profile (the allograph bank of the
/// random prior and a population group's forms). Their rendering on the
/// pinned engine is not coherent yet (letters overlap around own-structure
/// glyphs, entry and exit ligatures are kept in the letter spans), so the
/// default keeps none: writers then use the forms of their school hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LetterForms {
    /// No profile letter form.
    #[default]
    None,
    /// Only forms drawn over the school glyph's structure.
    SchoolStructure,
    /// Every form, own-structure ones included.
    All,
}

impl LetterForms {
    /// The forms of `letters` this setting keeps; letters left without a
    /// form are dropped.
    pub fn keep(self, letters: BTreeMap<char, Vec<Allograph>>) -> BTreeMap<char, Vec<Allograph>> {
        letters
            .into_iter()
            .filter_map(|(ch, forms)| {
                let forms: Vec<_> = forms
                    .into_iter()
                    .filter(|a| match self {
                        LetterForms::None => false,
                        LetterForms::SchoolStructure => !a.own_structure,
                        LetterForms::All => true,
                    })
                    .collect();
                (!forms.is_empty()).then_some((ch, forms))
            })
            .collect()
    }
}

/// Connection level of a random writer: print-like, mixed or cursive, with
/// the probability of each and the range of its mean connection rate.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Connect {
    pub print: f64,
    pub mixed: f64,
    pub cursive: f64,
    pub print_rate: Bounds,
    pub mixed_rate: Bounds,
    pub cursive_rate: Bounds,
    /// Standard deviation of a pair's rate around the writer's mean.
    pub pair_sd: f64,
}

/// The random style prior. Ranges are uniform unless named log-uniform;
/// single numbers are Bernoulli probabilities. See
/// `data/synth/m212/random.toml` for the documented values.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Prior {
    /// Slant in degrees from the vertical, positive to the right.
    pub slant_deg: Bounds,
    /// Log-uniform letter width factor.
    pub width: Bounds,
    /// Ascender and descender stretch.
    pub ascender: Bounds,
    pub descender: Bounds,
    /// Extra space after each letter, in body heights.
    pub letter_spacing: Bounds,
    pub word_spacing: Bounds,
    pub baseline_angle_deg: Bounds,
    /// Log-uniform pen speed and pause factors.
    pub speed: Bounds,
    pub pause: Bounds,
    pub bend_slowdown: Bounds,
    /// Engine variation, then a log-uniform factor per jitter channel.
    pub variation: Bounds,
    pub jitter: Bounds,
    pub word_spacing_jitter: Bounds,
    pub shape_jitter: Bounds,
    pub upper_loops: f64,
    pub lower_loops: f64,
    pub eyelets: f64,
    pub lift_before_rounds: f64,
    pub marks_after_word: f64,
    pub defer_marks: f64,
    pub print_capitals: f64,
    pub left_handed: f64,
    pub connect: Connect,
    /// Share of letters written with a form from the population's allograph
    /// bank, uniform per writer. Ignored without a population file.
    pub bank_share: Bounds,
}

fn check(
    key: &str,
    [lo, hi]: Bounds,
    allowed: std::ops::RangeInclusive<f64>,
) -> Result<(), String> {
    if lo <= hi && allowed.contains(&lo) && allowed.contains(&hi) {
        Ok(())
    } else {
        Err(format!(
            "style.prior.{key}: expected ordered bounds within {allowed:?}"
        ))
    }
}

fn probability(key: &str, p: f64) -> Result<(), String> {
    if (0.0..=1.0).contains(&p) {
        Ok(())
    } else {
        Err(format!("style.prior.{key}: expected a probability"))
    }
}

impl StyleConfig {
    pub fn validate(&self) -> Result<(), String> {
        probability("population_share", self.population_share)?;
        if self.source == Source::Mixture
            && !(0.0 < self.population_share && self.population_share < 1.0)
        {
            return Err("style: a mixture needs 0 < population_share < 1".into());
        }
        self.prior.validate()
    }

    pub fn needs_population(&self) -> bool {
        matches!(self.source, Source::Population | Source::Mixture)
    }
}

impl Prior {
    pub fn validate(&self) -> Result<(), String> {
        let slant_max = 0.5_f64.atan().to_degrees();
        check("slant_deg", self.slant_deg, -slant_max..=slant_max)?;
        check("width", self.width, 0.5..=2.0)?;
        check("ascender", self.ascender, 0.4..=2.5)?;
        check("descender", self.descender, 0.4..=2.5)?;
        check("letter_spacing", self.letter_spacing, -0.3..=1.0)?;
        check("word_spacing", self.word_spacing, 0.1..=2.0)?;
        check("baseline_angle_deg", self.baseline_angle_deg, -10.0..=10.0)?;
        check("speed", self.speed, 0.1..=5.0)?;
        check("pause", self.pause, 0.1..=5.0)?;
        check("bend_slowdown", self.bend_slowdown, 0.0..=3.0)?;
        check("variation", self.variation, 0.0..=2.0)?;
        check("jitter", self.jitter, 0.01..=4.0)?;
        check("word_spacing_jitter", self.word_spacing_jitter, 0.0..=0.5)?;
        check("shape_jitter", self.shape_jitter, 0.0..=4.0)?;
        check("bank_share", self.bank_share, 0.0..=1.0)?;
        let c = &self.connect;
        check("connect.print_rate", c.print_rate, 0.0..=1.0)?;
        check("connect.mixed_rate", c.mixed_rate, 0.0..=1.0)?;
        check("connect.cursive_rate", c.cursive_rate, 0.0..=1.0)?;
        for (key, p) in [
            ("upper_loops", self.upper_loops),
            ("lower_loops", self.lower_loops),
            ("eyelets", self.eyelets),
            ("lift_before_rounds", self.lift_before_rounds),
            ("marks_after_word", self.marks_after_word),
            ("defer_marks", self.defer_marks),
            ("print_capitals", self.print_capitals),
            ("left_handed", self.left_handed),
            ("connect.print", c.print),
            ("connect.mixed", c.mixed),
            ("connect.cursive", c.cursive),
            ("connect.pair_sd", c.pair_sd),
        ] {
            probability(key, p)?;
        }
        if ((c.print + c.mixed + c.cursive) - 1.0).abs() > 1e-9 {
            return Err("style.prior.connect: print + mixed + cursive must be 1".into());
        }
        Ok(())
    }
}

/// One drawn writer: everything the engine needs, and a record of the draw.
#[derive(Clone, Debug)]
pub struct StyledWriter {
    pub seed: u64,
    pub pen: CursiveOptions,
    pub features: SchoolFeatures,
    pub french: FrenchStyle,
    pub writer: Writer,
    pub profile: StyleProfile,
    /// Drawn parameters, for the sample's provenance. No measured value.
    pub record: Value,
}

impl StyledWriter {
    /// Engine ink of `text` by this writer with the neutral profile: the
    /// reference of the coherence checks (crate::coherence).
    pub fn layout_neutral(&self, text: &str, seed: u64) -> Result<Vec<PenPoint>, LayoutError> {
        layout_school_styled(
            text,
            seed,
            &self.pen,
            &self.french,
            &self.features,
            &self.writer,
            MarkSchedule::default(),
            &StyleProfile::NEUTRAL,
        )
        .map(|g| g.points)
    }

    /// The profile's ascender and descender stretch.
    pub fn stretch(&self) -> (f64, f64) {
        (self.profile.global.ascender, self.profile.global.descender)
    }

    /// Engine ink of `text` in this writer's style. A character the writer's
    /// forms cannot draw falls back to the hand's forms, then to the
    /// neutral style; the first error is returned if both fail.
    pub fn layout(&self, text: &str, seed: u64) -> Result<Vec<PenPoint>, LayoutError> {
        let run = |profile: &StyleProfile| {
            layout_school_styled(
                text,
                seed,
                &self.pen,
                &self.french,
                &self.features,
                &self.writer,
                MarkSchedule::default(),
                profile,
            )
            .map(|g| g.points)
        };
        run(&self.profile).or_else(|first| {
            let hand_forms = StyleProfile {
                letters: BTreeMap::new(),
                ..self.profile.clone()
            };
            run(&hand_forms)
                .or_else(|_| run(&StyleProfile::NEUTRAL))
                .map_err(|_| first)
        })
    }
}

/// Uniform in `[lo, hi)`.
fn uniform(rng: &mut Rng, [lo, hi]: Bounds) -> f64 {
    lo + rng.f64() * (hi - lo)
}

/// Log-uniform in `[lo, hi)`.
fn log_uniform(rng: &mut Rng, [lo, hi]: Bounds) -> f64 {
    (lo.ln() + rng.f64() * (hi.ln() - lo.ln())).exp()
}

/// Standard normal (Box-Muller), clamped to ±2.5.
pub(crate) fn normal(rng: &mut Rng) -> f64 {
    let u = rng.f64().max(1e-12);
    let v = rng.f64();
    ((-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()).clamp(-2.5, 2.5)
}

fn pick<T: Copy>(rng: &mut Rng, items: &[T]) -> T {
    items[rng.usize(..items.len())]
}

fn logit(p: f64) -> f64 {
    let p = p.clamp(1e-4, 1.0 - 1e-4);
    (p / (1.0 - p)).ln()
}

fn sigmoid(x: f64) -> f64 {
    1.0 / (1.0 + (-x).exp())
}

/// Per-pair connection rates around a writer's mean rate.
fn pair_joins(rng: &mut Rng, mean: f64, sd: f64) -> BTreeMap<(char, char), JoinStyle> {
    let mut joins = BTreeMap::new();
    for a in PAIRS.chars() {
        for b in PAIRS.chars() {
            let p = (mean + sd * normal(rng)).clamp(0.0, 1.0);
            joins.insert(
                (a, b),
                JoinStyle {
                    p_connect: p,
                    exit_height: None,
                    entry_height: None,
                    curve: None,
                },
            );
        }
    }
    joins
}

/// A writer's own mixture of a letter's allographs: one form preferred,
/// the population's frequencies reweighted by a random factor each.
fn reweight(rng: &mut Rng, forms: &[Allograph]) -> Vec<Allograph> {
    let mut out: Vec<Allograph> = forms
        .iter()
        .map(|a| Allograph {
            frequency: a.frequency * log_uniform(rng, [0.25, 4.0]),
            ..a.clone()
        })
        .collect();
    let total: f64 = out.iter().map(|a| a.frequency).sum();
    for a in &mut out {
        a.frequency = (a.frequency / total).clamp(1e-3, 1.0);
    }
    out
}

/// Draw the writer of `seed`. `population` is required by the population
/// and mixture sources, and gives the random prior its allograph bank.
pub fn draw(cfg: &StyleConfig, population: Option<&Population>, seed: u64) -> StyledWriter {
    let mut rng = Rng::with_seed(seed ^ 0x6d32_3132_7374_796c);
    let from_population = match cfg.source {
        Source::School => return draw_school(&mut rng, seed),
        Source::Population => true,
        Source::Random => false,
        Source::Mixture => rng.f64() < cfg.population_share,
    };
    let mut writer = match (from_population, population) {
        (true, Some(p)) => draw_population(p, &mut rng, seed),
        _ => draw_random(&cfg.prior, population, &mut rng, seed),
    };
    // Filtered after drawing, so the setting changes no other draw.
    let letters = std::mem::take(&mut writer.profile.letters);
    writer.profile.letters = cfg.letter_forms.keep(letters);
    writer.record["letter_forms"] = json!(cfg.letter_forms);
    writer.record["profile_letters"] = json!(writer.profile.letters.len());
    debug_assert!(writer.profile.valid());
    writer
}

/// A school hand of `seed` with the neutral style: the fallback of a sample
/// whose styled writers all failed the coherence checks.
pub fn school(seed: u64) -> StyledWriter {
    let mut w = draw_school(&mut Rng::with_seed(seed ^ 0x6d32_3132_7363_686f), seed);
    w.record["fallback"] = json!(true);
    w
}

/// A school hand with its own pen and the neutral style.
fn draw_school(rng: &mut Rng, seed: u64) -> StyledWriter {
    let hand = pick(rng, &SCHOOL_HANDS);
    let features = hand.school_features().expect("school hand");
    StyledWriter {
        seed,
        pen: features.pen(),
        features,
        french: FrenchStyle::default(),
        writer: Writer::default(),
        profile: StyleProfile::NEUTRAL,
        record: json!({ "sampler": "school", "seed": seed, "hand": hand.name() }),
    }
}

fn draw_random(
    prior: &Prior,
    population: Option<&Population>,
    rng: &mut Rng,
    seed: u64,
) -> StyledWriter {
    let hand = pick(rng, &SCHOOL_HANDS);
    let mut features = hand.school_features().expect("school hand");
    let c = &prior.connect;
    let level = rng.f64();
    let (mode, rate) = if level < c.print {
        ("print", c.print_rate)
    } else if level < c.print + c.mixed {
        ("mixed", c.mixed_rate)
    } else {
        ("cursive", c.cursive_rate)
    };
    let connect = uniform(rng, rate);
    let print = mode == "print";
    // Forms: a print-like writer mostly uses the script forms and no loops.
    let script = if print { 0.8 } else { 0.25 };
    features.upper_loops = rng.f64() < if print { 0.1 } else { prior.upper_loops };
    features.lower_loops = rng.f64() < if print { 0.1 } else { prior.lower_loops };
    features.lower_hook = !features.lower_loops && rng.f64() < 0.5;
    features.broken_upper_loops = features.upper_loops && rng.f64() < 0.2;
    features.eyelets = rng.f64() < prior.eyelets;
    features.e_form = if rng.f64() < 0.5 {
        EForm::Looped
    } else {
        EForm::Broken
    };
    features.r_form = if rng.f64() < script {
        RForm::Script
    } else {
        RForm::Cursive
    };
    features.s_form = if rng.f64() < script {
        SForm::Script
    } else {
        pick(rng, &[SForm::Closed, SForm::DropFinalExit, SForm::Open])
    };
    features.z_form = if rng.f64() < script {
        ZForm::Script
    } else {
        ZForm::Looped
    };
    features.lead_in = pick(
        rng,
        &[
            LeadIn::Baseline,
            LeadIn::MidHeight,
            LeadIn::None,
            LeadIn::Ecole,
        ],
    );
    features.lift_before_rounds = rng.f64() < prior.lift_before_rounds;
    features.marks_after_word = rng.f64() < prior.marks_after_word;
    features.print_capitals = rng.f64() < prior.print_capitals;
    features.join_capitals = !features.print_capitals && rng.f64() < 0.5;
    features.mid_height_joins = rng.f64() < 0.2;
    if print {
        features.no_join_after = PRINT_LETTERS;
        features.lead_in = LeadIn::None;
    } else {
        features.no_join_after = "";
    }
    let slant = uniform(rng, prior.slant_deg)
        .to_radians()
        .tan()
        .clamp(-0.5, 0.5);
    features.slant = slant;
    let mut pen = features.pen();
    pen.slant = slant;
    pen.width = log_uniform(rng, prior.width);
    pen.word_spacing = uniform(rng, prior.word_spacing);
    pen.speed = log_uniform(rng, prior.speed);
    pen.variation = uniform(rng, prior.variation);
    // A pressure level and contrast of its own, within the engine's range.
    let level = uniform(rng, [0.3, 0.8]);
    let spread = uniform(rng, [0.0, 0.3]);
    pen.pressure_min = (level - spread).clamp(0.0, 1.0);
    pen.pressure_max = (level + spread).clamp(0.0, 1.0);
    let jitter = |rng: &mut Rng| log_uniform(rng, prior.jitter);
    let global = GlobalStyle {
        size: 1.0,
        ascender: uniform(rng, prior.ascender),
        descender: uniform(rng, prior.descender),
        letter_spacing: uniform(rng, prior.letter_spacing),
        baseline_angle: uniform(rng, prior.baseline_angle_deg),
        jitter: Jitter {
            height: jitter(rng),
            width: jitter(rng),
            baseline: jitter(rng),
            lean: jitter(rng),
            bow: jitter(rng),
            rhythm: jitter(rng),
            word_spacing: uniform(rng, prior.word_spacing_jitter),
            shape: uniform(rng, prior.shape_jitter),
        },
        pause: log_uniform(rng, prior.pause),
        bend_slowdown: uniform(rng, prior.bend_slowdown),
        pressure_curve: Vec::new(),
    };
    let joins = pair_joins(rng, connect, c.pair_sd);
    // Letter forms from the bank: each letter independently, at the
    // writer's own share.
    let share = population.map_or(0.0, |_| uniform(rng, prior.bank_share));
    let mut letters = BTreeMap::new();
    if let Some(p) = population {
        for (ch, forms) in p.bank() {
            if rng.f64() < share {
                letters.insert(ch, reweight(rng, &forms));
            }
        }
    }
    let french = FrenchStyle {
        lift_before_rounds: features.lift_before_rounds,
        defer_marks: rng.f64() < prior.defer_marks,
        ..FrenchStyle::default()
    };
    let handedness = if rng.f64() < prior.left_handed {
        Handedness::Left
    } else {
        Handedness::Right
    };
    let record = json!({
        "sampler": "random", "seed": seed, "hand": hand.name(), "connect_mode": mode,
        "connect": connect, "slant": pen.slant, "width": pen.width,
        "word_spacing": pen.word_spacing, "speed": pen.speed, "variation": pen.variation,
        "ascender": global.ascender, "descender": global.descender,
        "letter_spacing": global.letter_spacing, "pause": global.pause,
        "upper_loops": features.upper_loops, "lower_loops": features.lower_loops,
        "bank_letters": letters.len(), "left_handed": handedness == Handedness::Left,
    });
    StyledWriter {
        seed,
        pen,
        features,
        french,
        writer: Writer {
            handedness,
            ..Writer::default()
        },
        profile: StyleProfile {
            global,
            letters,
            joins,
        },
        record,
    }
}

fn draw_population(p: &Population, rng: &mut Rng, seed: u64) -> StyledWriter {
    let g = p.pick_group(rng.f64());
    let group = &p.groups[g];
    let v = p.draw_engine(g, rng);
    let get = |name: &str, default: f64| v.get(name).copied().unwrap_or(default);
    let mut features = FrenchHand::Traditionnelle
        .school_features()
        .expect("school hand");
    let mut pen = features.pen();
    pen.variation = 0.3;
    pen.slant = get("slant", pen.slant).clamp(-0.5, 0.5);
    pen.width = get("width", pen.width).clamp(0.5, 2.0);
    pen.word_spacing = get("word_spacing", pen.word_spacing).clamp(0.1, 2.0);
    pen.variation = get("variation", pen.variation).clamp(0.0, 2.0);
    pen.speed = get("speed", pen.speed).clamp(0.1, 5.0);
    pen.pressure_min = get("pressure_min", pen.pressure_min).clamp(0.0, 1.0);
    pen.pressure_max = get("pressure_max", pen.pressure_max).clamp(pen.pressure_min, 1.0);
    features.slant = pen.slant;
    features.upper_loops = rng.f64() < p.binary("upper_loops", 0.5);
    features.lift_before_rounds = rng.f64() < p.binary("lift_before_rounds", 0.5);
    let base = features.proportions.unwrap_or(SchoolProportions {
        upper_height: 2.5,
        lower_depth: 1.5,
        t_height: 2.0,
        d_height: 2.5,
    });
    let upper = get("upper_height", base.upper_height).clamp(1.0, 5.0);
    features.proportions = Some(SchoolProportions {
        upper_height: upper,
        d_height: upper,
        lower_depth: get("lower_depth", base.lower_depth).clamp(0.25, 4.0),
        ..base
    });
    let global = GlobalStyle {
        baseline_angle: get("baseline_angle", 0.0).clamp(-10.0, 10.0),
        jitter: Jitter {
            baseline: get("baseline_jitter", 1.0).clamp(0.0, 4.0),
            ..Jitter::NEUTRAL
        },
        pause: get("pause", 1.0).clamp(0.1, 5.0),
        ..GlobalStyle::NEUTRAL
    };
    // The group's pair rates, shifted on the logit scale by the writer's
    // own tendency to lift.
    let shift = 0.6 * normal(rng);
    let joins = group
        .joins
        .iter()
        .map(|(k, j)| {
            let mut j = j.clone();
            j.p_connect = sigmoid(logit(j.p_connect) + shift);
            (*k, j)
        })
        .collect();
    let letters = group
        .letters
        .iter()
        .map(|(ch, forms)| (*ch, reweight(rng, forms)))
        .collect();
    let french = FrenchStyle {
        lift_before_rounds: features.lift_before_rounds,
        defer_marks: rng.f64() < 0.5,
        ..FrenchStyle::default()
    };
    let record = json!({
        "sampler": "population", "seed": seed, "group": g, "hand": "traditionnelle",
        "slant": pen.slant, "width": pen.width, "word_spacing": pen.word_spacing,
        "speed": pen.speed, "variation": pen.variation, "pause": global.pause,
        "connect_shift": shift, "upper_loops": features.upper_loops,
        "lift_before_rounds": features.lift_before_rounds,
    });
    StyledWriter {
        seed,
        pen,
        features,
        french,
        writer: Writer::default(),
        profile: StyleProfile {
            global,
            letters,
            joins,
        },
        record,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn config(source: Source) -> StyleConfig {
        let text = include_str!("../../../data/synth/m212/random.toml");
        let mut cfg: StyleConfig = toml::from_str::<toml::Table>(text).unwrap()["style"]
            .clone()
            .try_into()
            .unwrap();
        cfg.source = source;
        if source == Source::Mixture {
            cfg.population_share = 0.5;
        }
        cfg
    }

    #[test]
    fn the_documented_prior_is_valid() {
        config(Source::Random).validate().unwrap();
        let mut bad = config(Source::Random);
        bad.prior.slant_deg = [10.0, -10.0];
        assert!(bad.validate().is_err());
        let mut bad = config(Source::Mixture);
        bad.population_share = 1.0;
        assert!(bad.validate().is_err());
    }

    #[test]
    fn a_writer_is_a_function_of_its_seed() {
        let cfg = config(Source::Random);
        let a = draw(&cfg, None, 7);
        let b = draw(&cfg, None, 7);
        assert_eq!(a.record, b.record);
        assert_eq!(a.profile, b.profile);
        assert_eq!(
            a.layout("bonjour", 3).unwrap(),
            b.layout("bonjour", 3).unwrap()
        );
        assert_ne!(draw(&cfg, None, 8).record, a.record);
    }

    #[test]
    fn random_writers_are_valid_and_write_french_and_english() {
        let cfg = config(Source::Random);
        let mut modes = std::collections::BTreeSet::new();
        for seed in 0..60 {
            let w = draw(&cfg, None, seed);
            assert!(w.profile.valid(), "seed {seed}");
            modes.insert(w.record["connect_mode"].as_str().unwrap().to_owned());
            for text in ["Élève très âgé", "the quick brown fox", "Noël à 12h30."] {
                let points = w
                    .layout(text, seed)
                    .unwrap_or_else(|e| panic!("seed {seed} {text:?}: {e:?}"));
                assert!(points.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
                assert!(points.windows(2).all(|q| q[0].time_ms <= q[1].time_ms));
            }
        }
        assert_eq!(modes.len(), 3, "{modes:?}");
    }

    #[test]
    fn school_writers_are_the_five_school_hands_unstyled() {
        let cfg = config(Source::School);
        assert!(!cfg.needs_population());
        let hands: std::collections::BTreeSet<_> = (0..60)
            .map(|seed| {
                let w = draw(&cfg, None, seed);
                assert_eq!(w.profile, StyleProfile::NEUTRAL);
                w.layout("Noël, the fox", seed).unwrap();
                w.record["hand"].as_str().unwrap().to_owned()
            })
            .collect();
        assert_eq!(hands.len(), SCHOOL_HANDS.len());
    }

    #[test]
    fn print_writers_lift_more_than_cursive_writers() {
        let cfg = config(Source::Random);
        let lifts = |w: &StyledWriter| {
            let p = w.layout("minimum", 1).unwrap();
            p.windows(2)
                .filter(|q| q[0].pen_down != 0 && q[1].pen_down == 0)
                .count()
        };
        let (mut print, mut cursive) = (Vec::new(), Vec::new());
        for seed in 0..80 {
            let w = draw(&cfg, None, seed);
            match w.record["connect_mode"].as_str().unwrap() {
                "print" => print.push(lifts(&w)),
                "cursive" => cursive.push(lifts(&w)),
                _ => {}
            }
        }
        let mean = |v: &[usize]| v.iter().sum::<usize>() as f64 / v.len() as f64;
        assert!(mean(&print) > mean(&cursive) + 2.0, "{print:?} {cursive:?}");
    }
}
