//! Test generation in one writer's style (ADR 0043, section 4 and rule 6).
//!
//! First step of the engine series: only global parameters. The pinned
//! Cursive engine's slant, width, word spacing, speed, variation, ascender and
//! descender proportions, loops and lifts before round letters are fitted so
//! that the engine's own ink, measured with the same definitions, matches the
//! profile's summary measures. Letter templates and join curves come later.
//!
//! The result is a preview held in memory: never written, never exported.
//! Signatures, names and the credit name are refused.
use inkcommons_cursive::{
    layout_school_with_options, CursiveOptions, FrenchHand, FrenchStyle, PenPoint, SchoolFeatures,
    SchoolProportions,
};
use inkcommons_graphometry::style::{measure_line, AlignedLine, LineStyle};
use inkcommons_recognizer::{Ink, Point, Stroke};
use serde_json::{json, Value};

/// Lines the fit is measured on; fixed, so a fit is reproducible.
const CALIBRATION: [&str; 2] = [
    "le chat boit du lait dans la cuisine",
    "the quick brown fox jumps over a lazy dog",
];
const SEEDS: [u64; 2] = [11, 23];

/// A pen parameter: profile measure, search range, engine measure, setter.
type Knob = (
    &'static str,
    f64,
    f64,
    fn(&LineStyle) -> Option<f64>,
    fn(&mut CursiveOptions, f64),
);

/// Fitted engine settings.
#[derive(Clone, Debug)]
pub struct Fitted {
    pub pen: CursiveOptions,
    pub features: SchoolFeatures,
    /// Parameter name, value; for the page.
    pub fitted: Vec<(&'static str, f64)>,
}

fn central(profile: &Value, key: &str) -> Option<f64> {
    let m = &profile["measures"][key];
    if m["status"] != "ok" {
        return None;
    }
    m["within"]["median"]
        .as_f64()
        .or_else(|| m["within"]["mean"].as_f64())
}

fn ink_of(points: &[PenPoint], scale: f64) -> (Ink, Vec<Vec<u32>>) {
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

/// Mean of one measure over the calibration lines.
fn measured(
    pen: &CursiveOptions,
    features: &SchoolFeatures,
    pick: fn(&LineStyle) -> Option<f64>,
) -> Option<f64> {
    let mut values = Vec::new();
    for text in CALIBRATION {
        for seed in SEEDS {
            let points =
                layout_school_with_options(text, seed, pen, &FrenchStyle::default(), features)
                    .ok()?;
            let (ink, letters) = ink_of(&points, 1.0);
            let style = measure_line(&AlignedLine {
                ink: &ink,
                letters: &letters,
                text,
            })
            .ok()?;
            values.extend(pick(&style));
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

/// Fit the global parameters to the profile's summary measures. Missing
/// measures keep the hand's defaults.
pub fn fit(profile: &Value) -> Fitted {
    let mut features = FrenchHand::Traditionnelle
        .school_features()
        .expect("school hand");
    let mut pen = features.pen();
    pen.variation = 0.3;
    let mut fitted = Vec::new();
    if let Some(deg) = central(profile, "word.slant") {
        pen.slant = deg.to_radians().tan().clamp(-0.3, 0.7);
        fitted.push(("slant", pen.slant));
    }
    if let Some(r) = central(profile, "stroke.lift_before_round") {
        features.lift_before_rounds = r >= 0.5;
    }
    if let Some(r) = central(profile, "letter.looped_ascenders") {
        features.upper_loops = r >= 0.5;
    }
    let mut proportions = features.proportions.unwrap_or(SchoolProportions {
        upper_height: 2.5,
        lower_depth: 1.5,
        t_height: 2.0,
        d_height: 2.5,
    });
    // Two passes: width and word spacing interact.
    for _ in 0..2 {
        if let Some(t) = central(profile, "letter.ascender_ratio") {
            let r = bisect(1.6, 3.6, t, |v| {
                let f = SchoolFeatures {
                    proportions: Some(SchoolProportions {
                        upper_height: v,
                        d_height: v,
                        ..proportions
                    }),
                    ..features
                };
                measured(&pen, &f, |s| s.ascender_ratio)
            });
            if let Some(v) = r {
                proportions.upper_height = v;
                proportions.d_height = v;
            }
        }
        if let Some(t) = central(profile, "letter.descender_ratio") {
            let r = bisect(0.6, 2.6, t, |v| {
                let f = SchoolFeatures {
                    proportions: Some(SchoolProportions {
                        lower_depth: v,
                        ..proportions
                    }),
                    ..features
                };
                measured(&pen, &f, |s| s.descender_ratio)
            });
            if let Some(v) = r {
                proportions.lower_depth = v;
            }
        }
        features.proportions = Some(proportions);
        let params: [Knob; 4] = [
            (
                "word.letter_width",
                0.5,
                1.8,
                |s| s.letter_width,
                |p, v| p.width = v,
            ),
            (
                "word.gap",
                0.1,
                1.6,
                |s| s.word_gap,
                |p, v| p.word_spacing = v,
            ),
            (
                "letter.height_cv",
                0.0,
                1.6,
                |s| s.height_cv,
                |p, v| p.variation = v,
            ),
            (
                "kinematics.speed",
                0.3,
                2.5,
                |s| s.speed,
                |p, v| p.speed = v,
            ),
        ];
        for (key, lo, hi, pick, set) in params {
            let Some(t) = central(profile, key) else {
                continue;
            };
            let r = bisect(lo, hi, t, |v| {
                let mut p = pen;
                set(&mut p, v);
                measured(&p, &features, pick)
            });
            if let Some(v) = r {
                set(&mut pen, v);
            }
        }
    }
    fitted.extend([
        ("width", pen.width),
        ("word_spacing", pen.word_spacing),
        ("variation", pen.variation),
        ("speed", pen.speed),
        ("upper_height", proportions.upper_height),
        ("lower_depth", proportions.lower_depth),
        ("upper_loops", f64::from(u8::from(features.upper_loops))),
        (
            "lift_before_rounds",
            f64::from(u8::from(features.lift_before_rounds)),
        ),
    ]);
    Fitted {
        pen,
        features,
        fitted,
    }
}

/// Lower case, accents removed, for comparing words.
fn fold(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    text.nfd()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .flat_map(char::to_lowercase)
        .collect()
}

fn words(text: &str) -> Vec<String> {
    fold(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Name particles that are also ordinary words: never matched on their own.
const PARTICLES: [&str; 18] = [
    "de", "du", "des", "la", "le", "les", "van", "von", "der", "den", "di", "da", "del", "el",
    "al", "bin", "ben", "st",
];

/// Why a text may not be generated in a writer's style, if it may not:
/// signature wording, a capitalised name-like text, or any word of the
/// writer's names (credit name, address local part, configured names).
pub fn refusal(text: &str, names: &[String]) -> Option<String> {
    let text_words = words(text);
    if text_words.is_empty() {
        return Some("empty text".into());
    }
    let joined = format!(" {} ", text_words.join(" "));
    for phrase in [
        "signature",
        "signe",
        "lu et approuve",
        "bon pour accord",
        "signed",
        "yours sincerely",
        "paraphe",
    ] {
        if joined.contains(&format!(" {phrase} ")) {
            return Some("signatures are never generated in a writer's style".into());
        }
    }
    let letters_only = |s: &str| -> Vec<String> {
        fold(s)
            .split(|c: char| !c.is_alphabetic())
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect()
    };
    let text_letters = letters_only(text);
    for name in names {
        // Name tokens of two letters or more, digits and punctuation split off
        // (an address local part such as `j.dupont42`), particles left out.
        let parts = letters_only(name)
            .into_iter()
            .filter(|p| p.chars().count() >= 2 && !PARTICLES.contains(&p.as_str()));
        for part in parts {
            if text_letters.contains(&part) {
                return Some("the writer's name is never generated in their style".into());
            }
        }
    }
    // Two to four capitalised words and nothing else looks like a name.
    let raw: Vec<&str> = text.split_whitespace().collect();
    if (2..=4).contains(&raw.len())
        && raw.iter().all(|w| {
            let mut c = w.chars();
            c.next().is_some_and(char::is_uppercase)
                && c.all(|c| c.is_alphabetic() || c == '-' || c == '.')
        })
    {
        return Some("a text that looks like a name or a signature is refused".into());
    }
    None
}

/// The engine's ink for `text`, as the page's ink JSON. Never stored.
pub fn generate(f: &Fitted, text: &str, seed: u64) -> Result<Value, String> {
    let points =
        layout_school_with_options(text, seed, &f.pen, &FrenchStyle::default(), &f.features)
            .map_err(|e| format!("the engine cannot write this text: {e:?}"))?;
    // Engine units are about one x-height: scale so the page's rounding keeps the shapes.
    let (ink, _) = ink_of(&points, 40.0);
    let fitted: serde_json::Map<String, Value> = f
        .fitted
        .iter()
        .map(|(k, v)| ((*k).to_string(), json!((v * 1000.0).round() / 1000.0)))
        .collect();
    Ok(json!({ "ink": crate::store::ink_json(&ink), "fitted": fitted }))
}
