// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! A style profile turned into the Cursive engine's settings (ADR 0043,
//! section 4).
//!
//! Letter templates and joins per pair are read from the profile directly.
//! Global parameters are fitted: slant directly, the others by bisection so
//! that the engine's own ink, measured with the same definitions as the
//! profile, matches the profile's summary measures. The engine reads no file
//! and keeps no ink; callers decide what may be generated from whom.
use std::collections::BTreeMap;

use inkcommons_cursive::{
    layout_school_styled, Allograph, CursiveOptions, FrenchHand, FrenchStyle, JoinStyle,
    LayoutError, MarkSchedule, Mode, PenPoint, SchoolFeatures, SchoolProportions, ShapeModel,
    StyleProfile, Writer,
};
use inkcommons_recognizer::{Ink, Point, Stroke};
use serde_json::Value;

use crate::fidelity::dtw;
use crate::profile::{build, class_of, InputCounts, Options, Role, Sample, SampleMeta};
use crate::style::{measure_line, AlignedLine, LineStyle};

/// Instances an allograph needs to be drawn in its own structure.
pub const MIN_OWN: u64 = 5;

/// Characters a class-level join is expanded to.
const ALPHABET: &str = "abcdefghijklmnopqrstuvwxyzàâäçéèêëîïôöùûüœæ";

/// Lines the fit is measured on; fixed, so a fit is reproducible.
const CALIBRATION: [&str; 2] = [
    "le chat boit du lait dans la cuisine",
    "the quick brown fox jumps over a lazy dog",
];
const SEEDS: [u64; 2] = [11, 23];

/// Fitted engine settings for one profile.
#[derive(Clone, Debug)]
pub struct Fitted {
    pub pen: CursiveOptions,
    pub features: SchoolFeatures,
    pub style: StyleProfile,
    /// Parameter name and value, for display.
    pub fitted: Vec<(&'static str, f64)>,
}

impl Fitted {
    /// Engine ink for `text` in the fitted style. Same seed, same ink.
    pub fn write(&self, text: &str, seed: u64) -> Result<Vec<PenPoint>, LayoutError> {
        write(&self.pen, &self.features, &self.style, text, seed)
    }
}

fn write(
    pen: &CursiveOptions,
    features: &SchoolFeatures,
    style: &StyleProfile,
    text: &str,
    seed: u64,
) -> Result<Vec<PenPoint>, LayoutError> {
    layout_school_styled(
        text,
        seed,
        pen,
        &FrenchStyle::default(),
        features,
        &Writer::default(),
        MarkSchedule::default(),
        style,
    )
    .map(|g| g.points)
}

/// Central value of a summary with status ok: the median, else the mean.
pub fn central(summary: &Value) -> Option<f64> {
    if summary["status"] != "ok" {
        return None;
    }
    summary["within"]["median"]
        .as_f64()
        .or_else(|| summary["within"]["mean"].as_f64())
        .filter(|v| v.is_finite())
}

fn measure(profile: &Value, key: &str) -> Option<f64> {
    central(&profile["measures"][key])
}

/// Engine points as ink, with the letter index of every point.
pub fn ink_of(points: &[PenPoint], scale: f64) -> (Ink, Vec<Vec<u32>>) {
    let (mut ink, mut letters) = (Ink::default(), Vec::<Vec<u32>>::new());
    for p in points {
        if p.pen_down == 0 || ink.strokes.is_empty() {
            ink.strokes.push(Stroke { points: Vec::new() });
            letters.push(Vec::new());
        }
        ink.strokes.last_mut().unwrap().points.push(Point {
            x: (p.x * scale) as f32,
            y: (p.y * scale) as f32,
            t: Some(p.time_ms as f32),
            pressure: Some(p.pressure as f32),
        });
        letters.last_mut().unwrap().push(p.letter);
    }
    (ink, letters)
}

/// One measure of the engine's ink: a line measure, or the mean pressure.
#[derive(Clone, Copy)]
enum Probe {
    Line(fn(&LineStyle) -> Option<f64>),
    Pressure,
}

/// Mean of one measure over the calibration lines.
fn measured(
    pen: &CursiveOptions,
    features: &SchoolFeatures,
    style: &StyleProfile,
    probe: Probe,
) -> Option<f64> {
    let mut values = Vec::new();
    for text in CALIBRATION {
        for seed in SEEDS {
            let points = write(pen, features, style, text, seed).ok()?;
            match probe {
                Probe::Pressure => {
                    let down: Vec<f64> = points
                        .iter()
                        .filter(|p| p.pen_down != 0)
                        .map(|p| p.pressure)
                        .collect();
                    if !down.is_empty() {
                        values.push(down.iter().sum::<f64>() / down.len() as f64);
                    }
                }
                Probe::Line(pick) => {
                    let (ink, letters) = ink_of(&points, 1.0);
                    let line = measure_line(&AlignedLine {
                        ink: &ink,
                        letters: &letters,
                        text,
                    })
                    .ok()?;
                    values.extend(pick(&line));
                }
            }
        }
    }
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

/// Bisection on one engine parameter, assuming the measure grows with it.
fn bisect(lo: f64, hi: f64, target: f64, mut eval: impl FnMut(f64) -> Option<f64>) -> Option<f64> {
    let (mut lo, mut hi) = (lo, hi);
    let (f_lo, f_hi) = (eval(lo)?, eval(hi)?);
    if target <= f_lo {
        return Some(lo);
    }
    if target >= f_hi {
        return Some(hi);
    }
    for _ in 0..14 {
        let mid = (lo + hi) / 2.0;
        if eval(mid)? < target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some((lo + hi) / 2.0)
}

fn point(v: &Value) -> Option<(f64, f64)> {
    Some((v.get(0)?.as_f64()?, v.get(1)?.as_f64()?))
}

/// Largest mode variance the engine accepts (`ShapeModel` validity).
pub const MAX_MODE_VARIANCE: f64 = 4.0;

/// Largest standard deviation of one mode per point, in x-heights: a mode's
/// variance is capped at this squared times the number of points (mode
/// vectors have unit length). Wider modes are mostly alignment noise; at the
/// engine's 2.5 sigma clamp they would throw a stroke (an accent, a returned
/// stem) far from its place.
pub const MAX_MODE_SD: f64 = 0.15;

/// Savitzky-Golay smoothing (5 points, quadratic) of a polyline, ends kept:
/// takes out point-to-point wobble and keeps arches and turns.
pub fn smooth(points: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let n = points.len();
    if n < 5 {
        return points.to_vec();
    }
    const W: [f64; 5] = [-3.0, 12.0, 17.0, 12.0, -3.0];
    (0..n)
        .map(|i| {
            if i < 2 || i + 2 >= n {
                return points[i];
            }
            let (mut x, mut y) = (0.0, 0.0);
            for (k, w) in W.iter().enumerate() {
                x += w * points[i + k - 2].0;
                y += w * points[i + k - 2].1;
            }
            (x / 35.0, y / 35.0)
        })
        .collect()
}

/// The engine's shape model of a profile shape with status ok. The mean and
/// the mode vectors are smoothed ([`smooth`]); mode variances are capped at
/// [`MAX_MODE_SD`] per point and clamped to [`MAX_MODE_VARIANCE`].
pub fn shape_model(shape: &Value) -> Option<ShapeModel> {
    if shape["status"] != "ok" {
        return None;
    }
    let mean: Vec<(f64, f64)> = shape["mean"]
        .as_array()?
        .iter()
        .map(point)
        .collect::<Option<_>>()?;
    let cap = (MAX_MODE_SD * MAX_MODE_SD * mean.len() as f64).min(MAX_MODE_VARIANCE);
    let modes = shape["modes"]
        .as_array()
        .map(|modes| {
            modes
                .iter()
                .map(|m| {
                    let vector: Vec<(f64, f64)> = m["vector"]
                        .as_array()?
                        .iter()
                        .map(point)
                        .collect::<Option<_>>()?;
                    Some(Mode {
                        // A wider mode is kept at the cap rather than losing
                        // the writer's letter to the school glyph.
                        variance: m["variance"].as_f64()?.clamp(0.0, cap),
                        vector: smooth(&vector),
                    })
                })
                .collect::<Option<Vec<_>>>()
        })
        .unwrap_or(Some(Vec::new()))?;
    Some(ShapeModel {
        mean: smooth(&mean),
        modes,
    })
}

/// Whether the engine accepts a style built from these parts.
fn accepted(
    letters: BTreeMap<char, Vec<Allograph>>,
    joins: BTreeMap<(char, char), JoinStyle>,
) -> bool {
    StyleProfile {
        letters,
        joins,
        ..StyleProfile::default()
    }
    .valid()
}

/// Letter templates: allographs with status ok whose every stroke has a
/// shape with status ok. Characters the engine would refuse are left out.
pub fn letters(profile: &Value) -> BTreeMap<char, Vec<Allograph>> {
    let mut out = BTreeMap::new();
    let Some(entries) = profile["letters"].as_object() else {
        return out;
    };
    for (key, entry) in entries {
        let mut chars = key.chars();
        let (Some(ch), None) = (chars.next(), chars.next()) else {
            continue;
        };
        if entry["status"] != "ok" {
            continue;
        }
        let allographs: Vec<Allograph> = entry["allographs"]
            .as_object()
            .into_iter()
            .flat_map(|a| a.values())
            .filter(|a| a["status"] == "ok")
            .filter_map(|a| {
                let frequency = a["frequency"].as_f64().filter(|f| *f > 0.0)?;
                let n = a["n"].as_u64().unwrap_or(0);
                let strokes = a["strokes"]
                    .as_array()?
                    .iter()
                    .map(|s| shape_model(&s["shape"]))
                    .collect::<Option<Vec<_>>>()?;
                Some(Allograph {
                    frequency: frequency.min(1.0),
                    strokes,
                    // Well sampled: drawn in the writer's own strokes, even
                    // when they differ from the school glyph.
                    own_structure: n >= MIN_OWN,
                })
            })
            .collect();
        if !allographs.is_empty()
            && accepted(BTreeMap::from([(ch, allographs.clone())]), BTreeMap::new())
        {
            out.insert(ch, allographs);
        }
    }
    out
}

fn join_style(entry: &Value) -> Option<JoinStyle> {
    if entry["status"] != "ok" {
        return None;
    }
    let p_connect = central(&entry["p_connect"])?;
    // Exit and entry heights are not used: the letter templates carry the
    // writer's own connections, and moving them to the measured heights
    // made the synthetic writers' letters farther from their truth.
    let join = JoinStyle {
        p_connect: p_connect.clamp(0.0, 1.0),
        exit_height: None,
        entry_height: None,
        curve: shape_model(&entry["curve"]),
    };
    accepted(
        BTreeMap::new(),
        BTreeMap::from([(('a', 'b'), join.clone())]),
    )
    .then_some(join)
}

/// Join styles per letter pair: the pair's own entry with status ok, else
/// the entry of its letter classes (`round>body`) with status ok, for the
/// lowercase letters of French and English.
pub fn joins(profile: &Value) -> BTreeMap<(char, char), JoinStyle> {
    let mut out = BTreeMap::new();
    let Some(entries) = profile["joins"].as_object() else {
        return out;
    };
    for a in ALPHABET.chars() {
        for b in ALPHABET.chars() {
            let class = format!("{}>{}", class_of(a), class_of(b));
            let own = entries.get(&format!("{a}{b}")).and_then(join_style);
            if let Some(j) = own.or_else(|| entries.get(&class).and_then(join_style)) {
                out.insert((a, b), j);
            }
        }
    }
    // Pairs outside that alphabet (capitals, digits) with their own entry.
    for (key, entry) in entries {
        let mut chars = key.chars();
        if let (Some(a), Some(b), None) = (chars.next(), chars.next(), chars.next()) {
            if let Some(j) = join_style(entry) {
                out.entry((a, b)).or_insert(j);
            }
        }
    }
    out
}

/// A pen parameter: profile measure, search range, engine measure, setter.
type Knob = (
    &'static str,
    f64,
    f64,
    fn(&LineStyle) -> Option<f64>,
    fn(&mut CursiveOptions, &mut StyleProfile, f64),
);

/// Which parts of a profile drive the engine.
#[derive(Clone, Copy, Debug)]
pub struct Parts {
    /// Letter templates: allographs drawn with the writer's shapes, widths
    /// and stroke structure.
    pub letters: bool,
    /// Joins per pair of letters.
    pub joins: bool,
}

impl Parts {
    pub const ALL: Self = Self {
        letters: true,
        joins: true,
    };
    /// Global parameters only, the first preview.
    pub const GLOBAL: Self = Self {
        letters: false,
        joins: false,
    };
}

/// Lines that hold every lowercase letter of French and English several
/// times, for the school model's own letter shapes.
const SCHOOL_FORMS: [&str; 4] = [
    "the quick brown fox jumps over a lazy dog",
    "portez ce vieux whisky au juge blond qui fume",
    "voyez le brick geant que jexamine pres du wharf",
    "un pingouin chevauche le zebu avec sa jolie fourche",
];
const SCHOOL_FORM_SEEDS: [u64; 3] = [5, 17, 29];

/// Mean DTW distance, in x-heights, under which a template is the school
/// letter written by this pen: the school form is drawn instead.
pub const NEAR_SCHOOL: f64 = 0.05;

/// The templates that differ from the school model's own letters.
///
/// A writer's template is a mean of aligned instances: when the writer's
/// letter is the school letter, the engine's glyph (with the fitted pen) is
/// the cleaner drawing of it. The school letters are profiled the same way
/// as the writer's (the engine writes [SCHOOL_FORMS] with the fitted pen and
/// no template), and a template whose most frequent allograph is within
/// [NEAR_SCHOOL] of the school allograph with the same strokes is dropped.
fn near_school(
    templates: BTreeMap<char, Vec<Allograph>>,
    pen: &CursiveOptions,
    features: &SchoolFeatures,
    style: &StyleProfile,
) -> BTreeMap<char, Vec<Allograph>> {
    if templates.is_empty() {
        return templates;
    }
    let mut owned = Vec::new();
    for text in SCHOOL_FORMS {
        for seed in SCHOOL_FORM_SEEDS {
            if let Ok(points) = write(pen, features, style, text, seed) {
                let (ink, letters) = ink_of(&points, 30.0);
                owned.push((text, ink, letters));
            }
        }
    }
    let samples: Vec<Sample> = owned
        .iter()
        .map(|(text, ink, letters)| Sample {
            ink,
            text: Some(text),
            letters: Some(letters),
            role: Role::Training,
            meta: SampleMeta::default(),
        })
        .collect();
    let options = Options {
        bootstrap: 0,
        ..Options::default()
    };
    let school = letters(&build(&samples, &InputCounts::default(), &options));
    let path = |a: &Allograph| -> Vec<(f64, f64)> {
        a.strokes
            .iter()
            .flat_map(|s| s.mean.iter().copied())
            .collect()
    };
    templates
        .into_iter()
        .filter(|(c, own)| {
            let Some(main) = own
                .iter()
                .max_by(|a, b| a.frequency.total_cmp(&b.frequency))
            else {
                return false;
            };
            let near = school.get(c).is_some_and(|forms| {
                forms
                    .iter()
                    .filter(|f| f.strokes.len() == main.strokes.len())
                    .any(|f| dtw(&path(main), &path(f)) < NEAR_SCHOOL)
            });
            !near
        })
        .collect()
}

/// Fit the engine to a profile with every part. Missing measures keep the
/// hand's defaults.
pub fn fit(profile: &Value) -> Fitted {
    fit_with(profile, Parts::ALL)
}

/// Fit the engine to the chosen parts of a profile.
pub fn fit_with(profile: &Value, parts: Parts) -> Fitted {
    let mut features = FrenchHand::Traditionnelle
        .school_features()
        .expect("school hand");
    let mut pen = features.pen();
    pen.variation = 0.3;
    let mut style = StyleProfile {
        letters: if parts.letters {
            letters(profile)
        } else {
            BTreeMap::new()
        },
        joins: if parts.joins {
            joins(profile)
        } else {
            BTreeMap::new()
        },
        ..StyleProfile::default()
    };
    let mut fitted = Vec::new();
    if let Some(deg) = measure(profile, "word.slant") {
        pen.slant = deg.to_radians().tan().clamp(-0.3, 0.7);
        fitted.push(("slant", pen.slant));
    }
    if let Some(deg) = measure(profile, "line.baseline_angle") {
        style.global.baseline_angle = deg.clamp(-10.0, 10.0);
        fitted.push(("baseline_angle", style.global.baseline_angle));
    }
    if let Some(r) = measure(profile, "stroke.lift_before_round") {
        features.lift_before_rounds = r >= 0.5;
    }
    if let Some(r) = measure(profile, "letter.looped_ascenders") {
        features.upper_loops = r >= 0.5;
    }
    let mut proportions = features.proportions.unwrap_or(SchoolProportions {
        upper_height: 2.5,
        lower_depth: 1.5,
        t_height: 2.0,
        d_height: 2.5,
    });
    // Templates keep their own geometry (the engine does not stretch them by
    // the pen's width or proportions): letter shape knobs are fitted on the
    // school letters alone, then the templates are put back.
    let templates = std::mem::take(&mut style.letters);
    // Two passes: the parameters interact.
    for _ in 0..2 {
        if let Some(t) = measure(profile, "letter.ascender_ratio") {
            let r = bisect(1.6, 3.6, t, |v| {
                let f = SchoolFeatures {
                    proportions: Some(SchoolProportions {
                        upper_height: v,
                        d_height: v,
                        ..proportions
                    }),
                    ..features
                };
                measured(&pen, &f, &style, Probe::Line(|s| s.ascender_ratio))
            });
            if let Some(v) = r {
                proportions.upper_height = v;
                proportions.d_height = v;
            }
        }
        if let Some(t) = measure(profile, "letter.descender_ratio") {
            let r = bisect(0.6, 2.6, t, |v| {
                let f = SchoolFeatures {
                    proportions: Some(SchoolProportions {
                        lower_depth: v,
                        ..proportions
                    }),
                    ..features
                };
                measured(&pen, &f, &style, Probe::Line(|s| s.descender_ratio))
            });
            if let Some(v) = r {
                proportions.lower_depth = v;
            }
        }
        features.proportions = Some(proportions);
        let knobs: [Knob; 6] = [
            (
                "word.letter_width",
                0.5,
                1.8,
                |s| s.letter_width,
                |p, _, v| p.width = v,
            ),
            (
                "word.gap",
                0.1,
                1.6,
                |s| s.word_gap,
                |p, _, v| p.word_spacing = v,
            ),
            (
                "letter.height_cv",
                0.0,
                1.6,
                |s| s.height_cv,
                |p, _, v| p.variation = v,
            ),
            (
                "line.baseline_sd",
                0.0,
                4.0,
                |s| s.baseline_sd,
                |_, st, v| st.global.jitter.baseline = v,
            ),
            (
                "kinematics.speed",
                0.3,
                2.5,
                |s| s.speed,
                |p, _, v| p.speed = v,
            ),
            (
                "kinematics.pause",
                0.1,
                5.0,
                |s| s.pause_ms,
                |_, st, v| st.global.pause = v,
            ),
        ];
        for (key, lo, hi, pick, set) in knobs {
            let Some(t) = measure(profile, key) else {
                continue;
            };
            // Spacing and timing are measured on the whole line, templates included.
            let shape = matches!(key, "word.letter_width" | "letter.height_cv");
            let r = bisect(lo, hi, t, |v| {
                let (mut p, mut st) = (pen, style.clone());
                if !shape {
                    st.letters.clone_from(&templates);
                }
                set(&mut p, &mut st, v);
                measured(&p, &features, &st, Probe::Line(pick))
            });
            if let Some(v) = r {
                set(&mut pen, &mut style, v);
            }
        }
    }
    style.letters = near_school(templates, &pen, &features, &style);
    // Pressure level: shift the pressure range, keeping its width.
    if let Some(t) = central(&profile["pressure"]["level"]) {
        let (lo, hi) = (pen.pressure_min, pen.pressure_max);
        let shifted = |o: f64| CursiveOptions {
            pressure_min: (lo + o).clamp(0.0, 1.0),
            pressure_max: (hi + o).clamp(0.0, 1.0),
            ..pen
        };
        if let Some(o) = bisect(-1.0, 1.0, t, |o| {
            measured(&shifted(o), &features, &style, Probe::Pressure)
        }) {
            pen = shifted(o);
        }
    }
    fitted.extend([
        ("width", pen.width),
        ("word_spacing", pen.word_spacing),
        ("variation", pen.variation),
        ("speed", pen.speed),
        ("pressure_min", pen.pressure_min),
        ("pressure_max", pen.pressure_max),
        ("baseline_jitter", style.global.jitter.baseline),
        ("pause", style.global.pause),
        ("upper_height", proportions.upper_height),
        ("lower_depth", proportions.lower_depth),
        ("upper_loops", f64::from(u8::from(features.upper_loops))),
        (
            "lift_before_rounds",
            f64::from(u8::from(features.lift_before_rounds)),
        ),
        ("letter_templates", style.letters.len() as f64),
        ("pair_joins", style.joins.len() as f64),
    ]);
    Fitted {
        pen,
        features,
        style,
        fitted,
    }
}
