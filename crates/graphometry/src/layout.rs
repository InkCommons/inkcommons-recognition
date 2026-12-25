// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Multi-scale spatial style: written lines laid out as a page (ADR 0043,
//! engine step 7).
//!
//! A [LayoutStyle] holds the layout of a writer (from a style profile's
//! `layout` section, [LayoutStyle::from_profile]) or of one page drawn from a
//! population ([LayoutStyle::draw]). [write_page] stacks lines written by the
//! engine with it: at the line scale the bow of the baseline, word baseline
//! offsets and the size change along the line; at the page scale line
//! spacing, the left margin and its drift, and the size drift down the page.
//! Baseline angle, slant and word gaps stay with the engine.
//!
//! Every value the profile does not measure falls back to a neutral default
//! (the engine's flat lines, four x-heights apart, one margin), and
//! [LayoutStyle::defaults] names those keys so that a page can label them.
//! Lengths are in x-heights. The frame is the page's: y down.
use crate::engine::central;
use crate::page::{frame, PageLine};
use crate::style::LineStyle;
use inkcommons_recognizer::{Ink, Stroke};
use serde_json::Value;

/// Baseline to baseline distance without a measure: a ruled school page.
pub const DEFAULT_LINE_SPACING: f64 = 4.0;
/// Pen-up time between two lines, in milliseconds.
pub const LINE_PAUSE_MS: f64 = 600.0;

/// The layout of a page, in x-heights.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutStyle {
    /// Baseline to baseline distance, and its spread from line to line.
    pub line_spacing: f64,
    pub line_spacing_sd: f64,
    /// Change of the left margin per line (positive drifts right), and the
    /// spread of each line's start around that drift.
    pub margin_drift: f64,
    pub margin_sd: f64,
    /// Height of the middle of the baseline above its ends (positive arches).
    pub baseline_bow: f64,
    /// Spread of word baselines around the line's baseline.
    pub word_offset_sd: f64,
    /// Change of letter height per x-height of advance along a line.
    pub size_along_line: f64,
    /// Change of x-height per line down the page, over the page's (the
    /// middle line's).
    pub size_down_page: f64,
    /// Typical line length, when measured: a page may wrap to it.
    pub line_length: Option<f64>,
    /// Keys of the values that are defaults, not measures.
    pub defaults: Vec<&'static str>,
}

/// The keys of a [LayoutStyle], with the profile path each comes from.
pub const KEYS: [(&str, &str); 8] = [
    ("line_spacing", "line/spacing"),
    ("margin_drift", "line/margin_drift"),
    ("margin_sd", "line/left_margin"),
    ("baseline_bow", "line/baseline_bow"),
    ("word_offset_sd", "line/word_offset_sd"),
    ("size_along_line", "size_drift/along_line"),
    ("size_down_page", "size_drift/down_page"),
    ("line_length", "line/length"),
];

/// Plausible ranges: a value outside is a measurement accident, not a style.
const RANGES: [(&str, f64, f64); 9] = [
    ("line_spacing", 1.5, 12.0),
    ("line_spacing_sd", 0.0, 1.5),
    ("margin_drift", -2.0, 2.0),
    ("margin_sd", 0.0, 3.0),
    ("baseline_bow", -1.0, 1.0),
    ("word_offset_sd", 0.0, 0.5),
    ("size_along_line", -0.03, 0.03),
    ("size_down_page", -0.2, 0.2),
    ("line_length", 5.0, 200.0),
];

fn clamp(key: &str, v: f64) -> f64 {
    let (_, lo, hi) = RANGES.iter().find(|r| r.0 == key).expect("a known key");
    v.clamp(*lo, *hi)
}

fn at<'a>(layout: &'a Value, path: &str) -> &'a Value {
    path.split('/').fold(layout, |v, k| &v[k])
}

impl Default for LayoutStyle {
    /// The neutral layout, every key a default.
    fn default() -> Self {
        Self {
            line_spacing: DEFAULT_LINE_SPACING,
            line_spacing_sd: 0.0,
            margin_drift: 0.0,
            margin_sd: 0.0,
            baseline_bow: 0.0,
            word_offset_sd: 0.0,
            size_along_line: 0.0,
            size_down_page: 0.0,
            line_length: None,
            defaults: KEYS.iter().map(|k| k.0).collect(),
        }
    }
}

impl LayoutStyle {
    fn set(&mut self, key: &'static str, v: f64) {
        let v = clamp(key, v);
        match key {
            "line_spacing" => self.line_spacing = v,
            "line_spacing_sd" => self.line_spacing_sd = v,
            "margin_drift" => self.margin_drift = v,
            "margin_sd" => self.margin_sd = v,
            "baseline_bow" => self.baseline_bow = v,
            "word_offset_sd" => self.word_offset_sd = v,
            "size_along_line" => self.size_along_line = v,
            "size_down_page" => self.size_down_page = v,
            "line_length" => self.line_length = Some(v),
            _ => unreachable!("{key}"),
        }
        self.defaults.retain(|k| *k != key);
    }

    /// The layout of one writer: the central value of each `layout` measure
    /// with status `ok`, and its within-writer spread for line spacing and
    /// margins. Anything else keeps its default.
    pub fn from_profile(profile: &Value) -> Self {
        let layout = &profile["layout"];
        let mut out = Self::default();
        for (key, path) in KEYS {
            let summary = at(layout, path);
            let Some(v) = central(summary) else { continue };
            let sd = summary["within"]["sd"].as_f64().unwrap_or(0.0);
            match key {
                "line_spacing" => {
                    out.set(key, v);
                    out.set("line_spacing_sd", sd);
                }
                // The spread of the margins, less what the drift explains
                // over a page of five lines (variance of the line index 2).
                "margin_sd" => {}
                _ => out.set(key, v),
            }
        }
        if let Some(sd) = at(layout, "line/left_margin")["within"]["sd"]
            .as_f64()
            .filter(|_| at(layout, "line/left_margin")["status"] == "ok")
        {
            let drift = out.margin_drift;
            out.set("margin_sd", (sd * sd - 2.0 * drift * drift).max(0.0).sqrt());
        }
        out
    }

    /// The layout of one page drawn from a population profile: each value
    /// from the between-writer distribution (normal, by its mean and sd)
    /// with status `ok`, and the spreads from the pooled within-writer sd.
    /// A page drawn this way varies like the writers do, not only around
    /// the mean writer. Unavailable values keep their default.
    pub fn draw(population: &Value, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let layout = &population["layout"];
        let mut out = Self::default();
        for (key, path) in KEYS {
            let summary = at(layout, path);
            if summary["status"] != "ok" {
                continue;
            }
            let between = &summary["between"];
            let (Some(m), sd) = (
                between["mean"].as_f64(),
                between["sd"].as_f64().unwrap_or(0.0),
            ) else {
                continue;
            };
            let v = m + sd * rng.normal();
            let within = summary["within"]["sd"].as_f64().unwrap_or(0.0);
            match key {
                "line_spacing" => {
                    out.set(key, v);
                    out.set("line_spacing_sd", within);
                }
                "margin_sd" => out.set(key, within),
                // Spreads cannot be negative.
                "word_offset_sd" => out.set(key, v.max(0.0)),
                _ => out.set(key, v),
            }
        }
        out
    }

    /// Whether `key` (one of [KEYS]) is a default rather than a measure.
    pub fn is_default(&self, key: &str) -> bool {
        self.defaults.contains(&key)
    }
}

/// Seeded generator for the page's draws (splitmix64, Box-Muller).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed ^ 0x9e37_79b9_7f4a_7c15)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn uniform(&mut self) -> f64 {
        ((self.next() >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }

    fn normal(&mut self) -> f64 {
        let (u, v) = (self.uniform(), self.uniform());
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }
}

/// Where one line goes on the page, in x-heights of the page: its baseline
/// below the first one, its start right of the page's left edge, and its
/// scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub baseline: f64,
    pub start: f64,
    pub scale: f64,
}

/// The placements of `n` lines with `style`. Starts are shifted so that the
/// leftmost is 0.
pub fn placements(style: &LayoutStyle, n: usize, seed: u64) -> Vec<Placement> {
    let mut rng = Rng::new(seed.wrapping_add(1));
    let mut out: Vec<Placement> = Vec::with_capacity(n);
    let mut baseline = 0.0;
    // Sizes change about the middle line, whose x-height is the page's.
    let middle = n.saturating_sub(1) as f64 / 2.0;
    for k in 0..n {
        if k > 0 {
            let step = style.line_spacing + style.line_spacing_sd * rng.normal();
            baseline += step.max(1.5);
        }
        out.push(Placement {
            baseline,
            start: style.margin_drift * k as f64 + style.margin_sd * rng.normal(),
            scale: (1.0 + style.size_down_page * (k as f64 - middle)).max(0.3),
        });
    }
    let left = out.iter().map(|p| p.start).fold(f64::INFINITY, f64::min);
    for p in &mut out {
        p.start -= left;
    }
    out
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    v.retain(|x| x.is_finite());
    v.sort_by(f64::total_cmp);
    (!v.is_empty()).then(|| v[v.len() / 2])
}

/// The line-scale layout of one line, in place: the bow of its baseline,
/// word baseline offsets and the size change along it (about the middle of
/// the line, so that its median x-height stays). `base` is the height
/// of its baseline and `x_height` its x-height, in ink units.
pub fn shape_line(
    ink: &mut Ink,
    letters: &[Vec<u32>],
    text: &str,
    base: f64,
    x_height: f64,
    style: &LayoutStyle,
    seed: u64,
) {
    let mut rng = Rng::new(seed.wrapping_add(2));
    // Word of every character.
    let mut word = 0usize;
    let words: Vec<usize> = text
        .chars()
        .map(|c| {
            if c.is_whitespace() {
                word += 1;
            }
            word
        })
        .collect();
    let shifts: Vec<f64> = (0..=word)
        .map(|_| style.word_offset_sd * rng.normal())
        .collect();
    let (x0, x1) = ink
        .strokes
        .iter()
        .flat_map(|s| &s.points)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |r, p| {
            (r.0.min(f64::from(p.x)), r.1.max(f64::from(p.x)))
        });
    if x1 <= x0 || x_height.is_nan() || x_height <= 0.0 {
        return;
    }
    let (mid, half) = ((x0 + x1) / 2.0, (x1 - x0) / 2.0);
    for (s, l) in ink.strokes.iter_mut().zip(letters) {
        for (p, &c) in s.points.iter_mut().zip(l) {
            let x = f64::from(p.x);
            let u = (x - mid) / half;
            let height =
                (base - f64::from(p.y)) * (1.0 + style.size_along_line * (x - mid) / x_height);
            let lift = style.baseline_bow * (1.0 - u * u)
                - shifts[words.get(c as usize).copied().unwrap_or(0)];
            p.y = (base - height - lift * x_height) as f32;
        }
    }
}

/// The line-scale part of `style` that lines already written do not have,
/// so that the page measures as `style` rather than as the lines plus
/// `style`. The engine's own baseline jitter already gives the lines word
/// baseline offsets, some bow and some size change along the line:
///
/// - spreads add in quadrature, so the word offset spread applied is
///   `sqrt(max(0, target² − own²))`;
/// - levels add, so the bow and the size change applied are the target less
///   the lines' own median.
///
/// Only measured values are netted: a default (see [LayoutStyle::defaults])
/// adds nothing and leaves the engine's own jitter as it is. `own` are the
/// measures of the lines as written; without any, `style` is returned
/// unchanged. Page-scale values are placed by [write_page] alone and stay
/// as they are.
pub fn net_of(style: &LayoutStyle, own: &[LineStyle]) -> LayoutStyle {
    let level = |f: fn(&LineStyle) -> Option<f64>| median(own.iter().filter_map(f).collect());
    let mut out = style.clone();
    let measured = |key: &str| !style.is_default(key);
    if let Some(sd) = level(|l| l.word_offset_sd).filter(|_| measured("word_offset_sd")) {
        out.word_offset_sd = (style.word_offset_sd.powi(2) - sd.powi(2)).max(0.0).sqrt();
    }
    if let Some(bow) = level(|l| l.baseline_bow).filter(|_| measured("baseline_bow")) {
        out.baseline_bow = style.baseline_bow - bow;
    }
    if let Some(slope) = level(|l| l.size_slope).filter(|_| measured("size_along_line")) {
        out.size_along_line = style.size_along_line - slope;
    }
    out
}

/// Lines written by the engine (each with a character index per point into
/// its own text) laid out as one page with `style`, net of what the lines
/// already have ([net_of]): each line shaped ([shape_line]), scaled and moved to its [Placement], and its times
/// shifted after the previous line with a [LINE_PAUSE_MS] pause. Returns the
/// page's ink, a character index per point into the lines joined with `\n`,
/// and that text. Spacing and margins are in the page's x-height (the median
/// of its lines); each line keeps its own size, and a line without an
/// x-height is shaped with the page's.
pub fn write_page(
    lines: &[PageLine],
    style: &LayoutStyle,
    seed: u64,
) -> (Ink, Vec<Vec<u32>>, String) {
    let measured: Vec<_> = lines
        .iter()
        .map(|(ink, letters, text)| frame(ink, letters, text).ok().flatten())
        .collect();
    let own: Vec<LineStyle> = measured.iter().flatten().map(|f| f.style.clone()).collect();
    let shaped = net_of(style, &own);
    let frames: Vec<Option<(f64, f64, f64)>> = measured
        .iter()
        .map(|f| f.as_ref().map(|f| (f.x_height, f.base, f.start)))
        .collect();
    let x_height = median(frames.iter().flatten().map(|f| f.0).collect()).unwrap_or(1.0);
    let place = placements(style, lines.len(), seed);
    let (mut ink, mut letters, mut text) = (Ink::default(), Vec::new(), String::new());
    let (mut offset, mut clock) = (0u32, 0.0f32);
    for (k, ((line, line_letters, line_text), f)) in lines.iter().zip(&frames).enumerate() {
        if k > 0 {
            text.push('\n');
            offset += 1;
        }
        let (xh, base, start) = f.unwrap_or_else(|| {
            let (lo, bottom) = line
                .strokes
                .iter()
                .flat_map(|s| &s.points)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |r, p| {
                    (r.0.min(f64::from(p.x)), r.1.max(f64::from(p.y)))
                });
            (x_height, bottom, lo)
        });
        let mut part = line.clone();
        shape_line(
            &mut part,
            line_letters,
            line_text,
            base,
            xh,
            &shaped,
            seed.wrapping_add(k as u64 * 7919),
        );
        let p = place[k];
        // Each line keeps its own size, times the drift down the page.
        let s = p.scale;
        let begin = clock;
        let first = part
            .strokes
            .iter()
            .flat_map(|s| &s.points)
            .filter_map(|q| q.t)
            .fold(f32::INFINITY, f32::min);
        for stroke in &mut part.strokes {
            for q in &mut stroke.points {
                q.x = ((f64::from(q.x) - start) * s + p.start * x_height) as f32;
                q.y = ((f64::from(q.y) - base) * s + p.baseline * x_height) as f32;
                if let Some(t) = q.t.as_mut() {
                    *t = *t - first + begin;
                    clock = clock.max(*t);
                }
            }
        }
        if first.is_finite() {
            clock += LINE_PAUSE_MS as f32;
        }
        letters.extend(
            line_letters
                .iter()
                .map(|l| l.iter().map(|c| c + offset).collect::<Vec<u32>>()),
        );
        ink.strokes.extend(
            part.strokes
                .into_iter()
                .map(|s| Stroke { points: s.points }),
        );
        offset += line_text.chars().count() as u32;
        text.push_str(line_text);
    }
    (ink, letters, text)
}
