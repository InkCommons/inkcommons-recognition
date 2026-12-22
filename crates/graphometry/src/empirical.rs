// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! A narrowly conditioned, experimental empirical geometry baseline.
//!
//! This samples whole-word aspect ratio for one confirmed transcription. It
//! does not fit handwriting dynamics or claim population representativeness.
//! Fitting only authorized training examples and keeping profiles private are
//! caller responsibilities. A profile containing individual ratios is not
//! anonymous, even if names are absent.
use inkcommons_cursive::{export_inkml, layout_french_hand, FrenchHand, FrenchStyle, PenPoint};
use inkcommons_recognizer::Ink;
use serde::Serialize;

/// The caller asserts X and Y have the same unit and scale within every sample.
/// Do not construct this assertion just because the input contains X/Y values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisAssumption {
    SameUnitAndScale,
}

/// One caller-confirmed transcription and its unmodified stroke data.
pub struct Example<'a> {
    pub transcript: &'a str,
    pub ink: &'a Ink,
}

/// Raw empirical aspect ratios conditioned on a single text.
/// This can contain sensitive individual-level information; keep it private.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Profile {
    version: &'static str,
    transcript: String,
    aspect_ratios: Vec<f64>,
    axes: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FitError {
    EmptyExamples,
    TooManyExamples,
    InvalidTranscript,
    MixedTranscripts,
    DegenerateInk,
    NonFiniteCoordinate,
    TooManyPoints,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SynthesisError {
    Layout,
    DegenerateLayout,
    ExcessiveScale,
    Export,
}

/// Synthetic ink and the sampled experimental geometry; no real ink is copied.
#[derive(Clone, Debug, PartialEq)]
pub struct Synthetic {
    pub inkml: String,
    pub target_aspect: f64,
    pub horizontal_scale: f64,
}

/// Fit raw bounding-box width/height ratios for the same confirmed text.
///
/// Translation and uniform scale do not affect the ratio. Anisotropic device
/// scaling, segmentation errors, content mismatch and small samples do. The
/// caller must verify the axis assumption and ensure all use is authorized.
pub fn fit(examples: &[Example<'_>], _axes: AxisAssumption) -> Result<Profile, FitError> {
    let first = examples.first().ok_or(FitError::EmptyExamples)?;
    if examples.len() > 1024 {
        return Err(FitError::TooManyExamples);
    }
    if first.transcript.trim().is_empty() || first.transcript.chars().count() > 128 {
        return Err(FitError::InvalidTranscript);
    }
    let mut ratios = Vec::with_capacity(examples.len());
    for example in examples {
        if example.transcript != first.transcript {
            return Err(FitError::MixedTranscripts);
        }
        let mut points = 0_usize;
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        );
        for point in example.ink.strokes.iter().flat_map(|stroke| &stroke.points) {
            points += 1;
            if points > 200_000 {
                return Err(FitError::TooManyPoints);
            }
            if !point.x.is_finite() || !point.y.is_finite() {
                return Err(FitError::NonFiniteCoordinate);
            }
            let (x, y) = (f64::from(point.x), f64::from(point.y));
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        let (width, height) = (max_x - min_x, max_y - min_y);
        if points == 0 || !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0
        {
            return Err(FitError::DegenerateInk);
        }
        ratios.push(width / height);
    }
    Ok(Profile {
        version: "empirical_word_aspect_v1",
        transcript: first.transcript.into(),
        aspect_ratios: ratios,
        axes: "caller_asserted_same_unit_and_scale",
    })
}

fn bounds(points: &[PenPoint]) -> Option<f64> {
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for p in points {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    let (w, h) = (max_x - min_x, max_y - min_y);
    (w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0).then_some(w / h)
}

// SplitMix64 with rejection sampling: reproducible without a runtime RNG.
fn sample_index(seed: u64, n: usize) -> usize {
    let n = n as u64;
    let threshold = n.wrapping_neg() % n;
    let mut state = seed;
    loop {
        state = state.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^= z >> 31;
        if z >= threshold {
            return (z % n) as usize;
        }
    }
}

/// Generate a synthetic Ecole-hand sample, using a seed to draw one ratio.
///
/// The same seed also drives the existing Cursive layout. Horizontal scaling
/// is global and bounded to [0.5, 2]; an unsupported request is rejected. No
/// sample strokes are copied. The exporter records the synthetic source,
/// method, seed and scaling; input transcript and ratios may remain sensitive.
pub fn synthesize(profile: &Profile, seed: u64) -> Result<Synthetic, SynthesisError> {
    let target_aspect = profile.aspect_ratios[sample_index(seed, profile.aspect_ratios.len())];
    let hand = FrenchHand::Ecole;
    let mut points = layout_french_hand(
        &profile.transcript,
        seed,
        &hand.pen(),
        &FrenchStyle::default(),
        hand,
    )
    .map_err(|_| SynthesisError::Layout)?;
    let initial = bounds(&points).ok_or(SynthesisError::DegenerateLayout)?;
    let horizontal_scale = target_aspect / initial;
    if !horizontal_scale.is_finite() || !(0.5..=2.0).contains(&horizontal_scale) {
        return Err(SynthesisError::ExcessiveScale);
    }
    for point in &mut points {
        point.x *= horizontal_scale;
    }
    let mut inkml = export_inkml(&profile.transcript, &points, hand.name(), seed, "fr")
        .map_err(|_| SynthesisError::Export)?;
    let marker = "  <context>\n";
    let offset = inkml.find(marker).ok_or(SynthesisError::Export)?;
    let annotations=format!("  <annotation type=\"inkcommons-graphometry-origin\">synthetic</annotation>\n  <annotation type=\"inkcommons-graphometry-generation\" encoding=\"application/json\">{{\"method\":\"empirical_word_aspect_v1\",\"cursive_revision\":\"70245e9b2f72606c13245925eecc9f82ece55368\",\"source_count\":{},\"seed\":\"{}\",\"target_aspect\":{},\"horizontal_scale\":{},\"timing\":\"synthetic\",\"pressure\":\"synthetic\",\"axes\":\"caller_asserted_same_unit_and_scale\"}}</annotation>\n",profile.aspect_ratios.len(),seed,target_aspect,horizontal_scale);
    inkml.insert_str(offset, &annotations);
    Ok(Synthetic {
        inkml,
        target_aspect,
        horizontal_scale,
    })
}
