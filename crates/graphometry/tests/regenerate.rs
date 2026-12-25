// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Profile, then generate, on synthetic writers: a smooth writer stays
//! smooth, a writer who joins most letters is regenerated joining as often
//! (with a d whose stem is a second stroke), and tall accents keep their
//! size and height.
use inkcommons_cursive::{
    layout_school_with_options, CursiveOptions, FrenchHand, FrenchStyle, PenPoint,
};
use inkcommons_graphometry::coherence::measure as coherence;
use inkcommons_graphometry::engine::{fit, ink_of};
use inkcommons_graphometry::profile::{build, InputCounts, Options, Role, Sample, SampleMeta};
use inkcommons_graphometry::style::{measure_line, AlignedLine};
use inkcommons_recognizer::Ink;
use serde_json::Value;

/// Engine body height, in engine units.
const BODY: f64 = 0.42;
/// Ink scale of the test lines.
const SCALE: f64 = 30.0;

const TEXTS: [&str; 8] = [
    "le dé du déluge",
    "une idée dodue",
    "été de dune",
    "décidé du don",
    "rédiger une ode",
    "la vérité du midi",
    "une dame modeste",
    "le défi de demain",
];

/// A seeded uniform draw in [-1, 1).
struct Draw(u64);

impl Draw {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

/// The writer's tall accent: a slightly curved tick from 1.8 to 2.5 body
/// heights over the baseline, leaning right, moved by up to `dx` and `dy`
/// body heights from one sample to the next.
const ACCENT_BOTTOM: f64 = 1.8;
const ACCENT_TOP: f64 = 2.5;

/// Synthetic writer: school lines, with the d's stem as a second stroke
/// from the top of the d (`split_d`) and tall accents (`tall_accents`).
fn writer(
    seeds: u64,
    split_d: bool,
    tall_accents: bool,
    noise: f64,
) -> Vec<(String, Ink, Vec<Vec<u32>>)> {
    written(seeds, split_d, tall_accents, noise)
        .into_iter()
        .map(|(text, points)| {
            let (ink, letters) = ink_of(&points, SCALE);
            (text, ink, letters)
        })
        .collect()
}

/// The synthetic writer's pen points, before conversion to ink.
fn written(
    seeds: u64,
    split_d: bool,
    tall_accents: bool,
    noise: f64,
) -> Vec<(String, Vec<PenPoint>)> {
    // A writer who joins round letters too.
    let mut features = FrenchHand::Traditionnelle.school_features().unwrap();
    features.lift_before_rounds = false;
    let pen = CursiveOptions {
        variation: 0.4,
        ..features.pen()
    };
    let mut draw = Draw(29);
    let mut out = Vec::new();
    for (i, text) in TEXTS.iter().enumerate() {
        let chars: Vec<char> = text.chars().collect();
        for seed in 0..seeds {
            let mut points = layout_school_with_options(
                text,
                100 * i as u64 + seed,
                &pen,
                &FrenchStyle::default(),
                &features,
            )
            .unwrap();
            if split_d {
                split_stems(&mut points, &chars);
            }
            // One join in ten lifted.
            lift_some(&mut points, &mut draw, 0.1);
            if tall_accents {
                let (dx, dy) = (0.15 * draw.next(), 0.1 * draw.next());
                retrace_accents(&mut points, &chars, dx, dy);
            }
            // Hand tremor: the pen wobbles up and down by `noise` body
            // heights, about every 0.3 body heights of path, its phase drawn
            // anew at each pen-down.
            let (mut arc, mut phase) = (0.0, 0.0);
            for k in 0..points.len() {
                if points[k].pen_down == 0 || k == 0 {
                    phase = std::f64::consts::PI * draw.next();
                    arc = 0.0;
                } else {
                    arc += (points[k].x - points[k - 1].x).hypot(points[k].y - points[k - 1].y);
                }
                let w = std::f64::consts::TAU * arc / (0.3 * BODY) + phase;
                points[k].y += noise * BODY * w.sin();
            }
            out.push((text.to_string(), points));
        }
    }
    out
}

/// Lift the pen at a share `rate` of the joins between two letters.
fn lift_some(points: &mut [PenPoint], draw: &mut Draw, rate: f64) {
    for k in 1..points.len() {
        let (a, b) = (points[k - 1], points[k]);
        if b.pen_down != 0 && a.letter != b.letter && (draw.next() + 1.0) / 2.0 < rate {
            points[k].pen_down = 0;
        }
    }
}

/// Lift the pen at the top of every d: its stem becomes a second stroke.
fn split_stems(points: &mut [PenPoint], chars: &[char]) {
    for (index, _) in chars.iter().enumerate().filter(|(_, c)| **c == 'd') {
        let top = (0..points.len())
            .filter(|&k| points[k].letter == index as u32 && points[k].pen_down != 0)
            .min_by(|&a, &b| points[a].y.total_cmp(&points[b].y));
        if let Some(k) = top.filter(|&k| k + 1 < points.len()) {
            points[k + 1].pen_down = 0;
        }
    }
}

/// Runs of `index` that start with a pen lift and lie above the body: its
/// marks, as ranges of points.
fn marks(points: &[PenPoint], index: u32) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut k = 0;
    while k < points.len() {
        if points[k].letter == index && points[k].pen_down == 0 {
            let end = (k + 1..points.len())
                .find(|&j| points[j].pen_down == 0 || points[j].letter != index)
                .unwrap_or(points.len());
            if (k..end).all(|j| -points[j].y > 1.1 * BODY) {
                out.push(k..end);
            }
            k = end;
        } else {
            k += 1;
        }
    }
    out
}

fn retrace_accents(points: &mut [PenPoint], chars: &[char], dx: f64, dy: f64) {
    for (index, _) in chars.iter().enumerate().filter(|(_, c)| **c == 'é') {
        for range in marks(points, index as u32) {
            let x0 = points[range.start].x + dx * BODY;
            let n = range.len().max(2) - 1;
            for (j, k) in range.enumerate() {
                let f = j as f64 / n as f64;
                let h = ACCENT_BOTTOM + dy + f * (ACCENT_TOP - ACCENT_BOTTOM);
                // Bottom first, leaning right, bowed a little.
                points[k].x = x0 + BODY * (0.2 * f + 0.05 * (std::f64::consts::PI * f).sin());
                points[k].y = -h * BODY;
            }
        }
    }
}

fn profile(lines: &[(String, Ink, Vec<Vec<u32>>)]) -> Value {
    let samples: Vec<Sample> = lines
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
    build(&samples, &InputCounts::default(), &options)
}

fn median(mut v: Vec<f64>) -> f64 {
    assert!(!v.is_empty());
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn central(profile: &Value, key: &str) -> f64 {
    profile["measures"][key]["within"]["median"]
        .as_f64()
        .unwrap_or_else(|| panic!("{key}: {}", profile["measures"][key]))
}

/// The profile's writer regenerated: every text, three seeds each.
fn regenerate(profile: &Value) -> Vec<(String, Vec<PenPoint>)> {
    let f = fit(profile);
    TEXTS
        .iter()
        .flat_map(|t| (1..=3).map(move |s| (t, s)))
        .map(|(t, s)| (t.to_string(), f.write(t, s).unwrap()))
        .collect()
}

#[test]
fn a_smooth_writer_stays_smooth() {
    let lines = writer(6, true, false, 0.008);
    let p = profile(&lines);
    let measured = central(&p, "stroke.tremor");
    let generated: Vec<f64> = regenerate(&p)
        .iter()
        .filter_map(|(text, points)| {
            let (ink, letters) = ink_of(points, SCALE);
            coherence(&AlignedLine {
                ink: &ink,
                letters: &letters,
                text,
            })
            .ok()?
            .tremor
        })
        .collect();
    let generated = median(generated);
    eprintln!("tremor: writer {measured:.4}, regenerated {generated:.4}");
    // A school hand: only its turns and cusps count.
    assert!(measured < 0.1, "the synthetic writer is smooth: {measured}");
    assert!(
        generated < measured + 0.01,
        "regenerated tremor {generated:.4} over the writer's {measured:.4}"
    );
}

#[test]
fn a_writer_who_joins_is_regenerated_joining_with_a_two_stroke_d() {
    let lines = writer(6, true, false, 0.0);
    let p = profile(&lines);
    let d = &p["letters"]["d"]["allographs"];
    assert!(
        d.as_object()
            .unwrap()
            .values()
            .any(|a| a["status"] == "ok" && a["strokes"].as_array().unwrap().len() == 2),
        "the profile's d has two strokes"
    );
    let measured = central(&p, "stroke.connection_rate");
    assert!(
        (0.8..0.97).contains(&measured),
        "a high connection rate, but not 1: {measured}"
    );
    let regenerated = regenerate(&p);
    let rates: Vec<f64> = regenerated
        .iter()
        .filter_map(|(text, points)| {
            let (ink, letters) = ink_of(points, SCALE);
            measure_line(&AlignedLine {
                ink: &ink,
                letters: &letters,
                text,
            })
            .ok()?
            .connection_rate
        })
        .collect();
    let generated = rates.iter().sum::<f64>() / rates.len() as f64;
    // After the two-stroke d in particular: d|e and d|u join as written.
    let (mut after_d, mut joined) = (0, 0);
    for (text, points) in &regenerated {
        let (ink, letters) = ink_of(points, SCALE);
        let c = coherence(&AlignedLine {
            ink: &ink,
            letters: &letters,
            text,
        })
        .unwrap();
        for (a, _, j) in c.boundaries {
            if a == 'd' {
                after_d += 1;
                joined += usize::from(j);
            }
        }
    }
    let after_d = joined as f64 / after_d as f64;
    eprintln!("connection: writer {measured:.3}, regenerated {generated:.3}, after d {after_d:.3}");
    assert!(
        (generated - measured).abs() < 0.1,
        "regenerated connection rate {generated:.3} against the writer's {measured:.3}"
    );
    assert!(after_d > 0.8, "joins after the d: {after_d:.3}");
}

#[test]
fn tall_accents_keep_their_size_and_height() {
    let points = written(6, false, true, 0.0);
    let lines = writer(6, false, true, 0.0);
    // Bottom, top, length and start right of the letter's body, in body
    // heights.
    let accents = |points: &[PenPoint], text: &str| -> Vec<(f64, f64, f64, f64)> {
        text.chars()
            .enumerate()
            .filter(|(_, c)| *c == 'é')
            .flat_map(|(i, _)| {
                let ranges = marks(points, i as u32);
                let left = (0..points.len())
                    .filter(|&k| points[k].letter == i as u32 && points[k].pen_down != 0)
                    .filter(|&k| !ranges.iter().any(|r| r.contains(&k)))
                    .map(|k| points[k].x)
                    .fold(f64::INFINITY, f64::min);
                ranges.into_iter().map(move |r| (r, left))
            })
            .map(|(r, left)| {
                let ys: Vec<f64> = points[r.clone()].iter().map(|p| -p.y / BODY).collect();
                let (a, b) = (&points[r.start], &points[r.end - 1]);
                let length = (b.x - a.x).hypot(b.y - a.y) / BODY;
                (
                    ys.iter().copied().fold(f64::INFINITY, f64::min),
                    ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                    length,
                    (a.x.min(b.x) - left) / BODY,
                )
            })
            .collect()
    };
    let p = profile(&lines);
    let regenerated = regenerate(&p);
    let generated: Vec<(f64, f64, f64, f64)> = regenerated
        .iter()
        .flat_map(|(text, points)| accents(points, text))
        .collect();
    assert!(generated.len() >= 20, "{} accents", generated.len());
    let pick = |v: &[(f64, f64, f64, f64)], k: usize| -> Vec<f64> {
        v.iter().map(|a| [a.0, a.1, a.2, a.3][k]).collect()
    };
    let written_at = median(pick(
        &points
            .iter()
            .flat_map(|(text, points)| accents(points, text))
            .collect::<Vec<_>>(),
        3,
    ));
    let (bottom, top, length, at) = (
        median(pick(&generated, 0)),
        median(pick(&generated, 1)),
        median(pick(&generated, 2)),
        median(pick(&generated, 3)),
    );
    let written = (ACCENT_TOP - ACCENT_BOTTOM).hypot(0.2);
    eprintln!(
        "accents: bottom {bottom:.3} top {top:.3} length {length:.3} at {at:.3} \
         (written length {written:.3}, at {written_at:.3})"
    );
    assert!((bottom - ACCENT_BOTTOM).abs() < 0.2, "bottom {bottom:.3}");
    assert!((top - ACCENT_TOP).abs() < 0.2, "top {top:.3}");
    assert!((length - written).abs() < 0.15, "length {length:.3}");
    assert!((at - written_at).abs() < 0.2, "at {at:.3}");
    // No accent far from the writer's: each within 0.4 body heights of the
    // written range and place, though the writer moves them by up to 0.15
    // sideways and 0.1 up or down.
    for (b, t, _, x) in &generated {
        assert!(
            *b > ACCENT_BOTTOM - 0.4 && *t < ACCENT_TOP + 0.4 && (x - written_at).abs() < 0.4,
            "accent from {b:.3} to {t:.3}, at {x:.3}"
        );
    }
}

/// Tops and bottoms of a path (sign changes of dy), turns included.
fn turns(path: &[(f64, f64)]) -> usize {
    path.windows(3)
        .filter(|w| (w[1].1 - w[0].1) * (w[2].1 - w[1].1) < 0.0)
        .count()
}

#[test]
fn letter_means_stay_smooth_under_hand_tremor() {
    // The engine's first stroke of each letter's most frequent form.
    let means = |noise: f64| {
        let p = profile(&writer(6, true, false, noise));
        inkcommons_graphometry::engine::letters(&p)
            .into_iter()
            .filter_map(|(c, forms)| {
                let main = forms
                    .into_iter()
                    .max_by(|a, b| a.frequency.total_cmp(&b.frequency))?;
                Some((c, main.strokes[0].mean.clone()))
            })
            .collect::<std::collections::BTreeMap<char, Vec<(f64, f64)>>>()
    };
    let (clean, shaky) = (means(0.0), means(0.04));
    let mut extra = 0;
    let mut letters = 0;
    for (c, m) in &shaky {
        let Some(base) = clean.get(c) else { continue };
        letters += 1;
        extra += turns(m).saturating_sub(turns(base));
    }
    eprintln!("extra turns over {letters} letters: {extra}");
    assert!(letters >= 10);
    // A wobble of the hand averages out instead of being kept at each
    // small top and bottom (about four extra turns a letter before).
    assert!(
        extra * 4 <= letters,
        "{extra} extra turns over {letters} letters"
    );
}
