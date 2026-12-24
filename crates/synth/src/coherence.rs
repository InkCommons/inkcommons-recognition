//! Coherence checks of a generated sample, so that a corpus keeps no line
//! whose letters overlap, whose body height wanders, whose ascenders or
//! descenders are out of proportion, or that an existing model cannot read
//! back. Measured on the engine's laid-out points (letter indices exact,
//! before corpus augmentation), except the read-back, which reads the final
//! ink. The `[coherence]` section of a configuration sets the thresholds;
//! inksynth then draws a sample again (a new layout seed and, for a styled
//! corpus, a new writer) until it passes, at most `max_attempts` times.
//!
//! Definitions (docs/data/style-sampler.md):
//! - body letters: a c e m n o r s u v w; ascender letters: b d h k l;
//!   descender letters: g j p q y. The box of a letter is the bounding box
//!   of every point the engine gives that letter index.
//! - body line: least-squares lines through the tops and through the
//!   bottoms of the body letters' boxes (a constant when fewer than three);
//!   the body height h at x is their distance.
//! - overlap: for every two letters of one word that are not neighbours
//!   (at least one letter between them) among the body, ascender and
//!   descender letters (not t, f, i, x, z or accented letters, whose bars
//!   and marks may reach over neighbours), the area of the intersection of
//!   their boxes within the body band (points between the top and bottom
//!   lines, a tenth of a body beyond each; loops above and below cross
//!   their neighbours in coherent cursive), over the smaller box, each box
//!   first widened and heightened to at least h / 4 about its centre; the
//!   largest value of the sample.
//! - body CV: standard deviation over mean of the body letters' box heights
//!   (at least three body letters).
//! - ascender and descender: the median over ascender (descender) letters of
//!   the extent above the top line (below the bottom line), in h at the
//!   letter's centre. For a styled writer, its part beyond a quarter body
//!   (the part the engine stretches) is divided by the same part of the
//!   writer laid out with the neutral profile and by the profile's stretch
//!   (`ascender`, `descender`): 1 means the stretch the profile asked for. Unstyled samples are not checked (no profile).
//! - read-back CER: edit distance of the greedy reading of the final ink
//!   over the length of the text, in characters.
use inkcommons_cursive::PenPoint;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::Bounds;

const BODY: &str = "acemnorsuvw";
const ASCENDERS: &str = "bdhkl";
const DESCENDERS: &str = "gjpqy";
/// Floor on a box's sides for the overlap, in body heights.
const MIN_SIDE: f64 = 0.25;
/// Margin of the body band for the overlap, in body heights.
const BAND: f64 = 0.1;

/// Letters the overlap compares: body, ascender and descender letters, not
/// those with a bar, a dot or a cross that may reach over neighbours
/// (t, f, i, j dots aside, x, z, accented letters).
fn checked(c: char) -> bool {
    BODY.contains(c) || ASCENDERS.contains(c) || DESCENDERS.contains(c)
}

/// The `[coherence]` section: thresholds a sample must meet.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Thresholds {
    pub max_overlap: f64,
    pub max_body_cv: f64,
    /// Accepted range of the ascender ratio to the profile's stretch.
    pub ascender: Bounds,
    /// Accepted range of the descender ratio to the profile's stretch.
    pub descender: Bounds,
    pub max_read_cer: f64,
    pub max_attempts: usize,
}

impl Thresholds {
    pub fn validate(&self) -> Result<(), String> {
        let ok = self.max_overlap >= 0.0
            && self.max_body_cv > 0.0
            && (0.0..=1.0).contains(&self.max_read_cer)
            && (1..=32).contains(&self.max_attempts)
            && self.ascender[0] > 0.0
            && self.ascender[0] < self.ascender[1]
            && self.descender[0] > 0.0
            && self.descender[0] < self.descender[1];
        ok.then_some(())
            .ok_or_else(|| "invalid [coherence] thresholds".to_string())
    }
}

/// Measures of one sample; `None` when the text has too few letters of the
/// kind (always passes).
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Measures {
    pub overlap: Option<f64>,
    pub body_cv: Option<f64>,
    pub ascender: Option<f64>,
    pub descender: Option<f64>,
    pub read_cer: Option<f64>,
}

impl Measures {
    /// Names of the checks this sample fails.
    pub fn failed(&self, t: &Thresholds) -> Vec<&'static str> {
        let mut out = Vec::new();
        let within = |v: Option<f64>, [lo, hi]: Bounds| v.is_none_or(|v| (lo..=hi).contains(&v));
        if self.overlap.is_some_and(|v| v > t.max_overlap) {
            out.push("overlap");
        }
        if self.body_cv.is_some_and(|v| v > t.max_body_cv) {
            out.push("body_cv");
        }
        if !within(self.ascender, t.ascender) {
            out.push("ascender");
        }
        if !within(self.descender, t.descender) {
            out.push("descender");
        }
        if self.read_cer.is_some_and(|v| v > t.max_read_cer) {
            out.push("read_cer");
        }
        out
    }
}

/// Names of every check, in report order.
pub const CHECKS: [&str; 5] = ["overlap", "body_cv", "ascender", "descender", "read_cer"];

#[derive(Clone, Copy, Debug)]
struct Box2 {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

impl Box2 {
    fn cx(&self) -> f64 {
        (self.x0 + self.x1) / 2.0
    }
    fn widened(&self, side: f64) -> Box2 {
        let (cx, cy) = (self.cx(), (self.y0 + self.y1) / 2.0);
        let (w, h) = ((self.x1 - self.x0).max(side), (self.y1 - self.y0).max(side));
        Box2 {
            x0: cx - w / 2.0,
            x1: cx + w / 2.0,
            y0: cy - h / 2.0,
            y1: cy + h / 2.0,
        }
    }
    fn area(&self) -> f64 {
        (self.x1 - self.x0) * (self.y1 - self.y0)
    }
    fn intersection(&self, o: &Box2) -> f64 {
        let w = self.x1.min(o.x1) - self.x0.max(o.x0);
        let h = self.y1.min(o.y1) - self.y0.max(o.y0);
        if w > 0.0 && h > 0.0 {
            w * h
        } else {
            0.0
        }
    }
}

/// Geometry of a laid-out sample (y grows downwards, as the engine writes).
pub struct Geometry {
    chars: Vec<char>,
    boxes: Vec<Option<Box2>>,
    /// Boxes of the points in the body band, for the overlap.
    core: Vec<Option<Box2>>,
    /// Top and bottom lines of the body: (intercept, slope) each.
    top: (f64, f64),
    bottom: (f64, f64),
    body: usize,
}

fn fit(points: &[(f64, f64)]) -> (f64, f64) {
    let n = points.len() as f64;
    let mx = points.iter().map(|p| p.0).sum::<f64>() / n;
    let my = points.iter().map(|p| p.1).sum::<f64>() / n;
    if points.len() < 3 {
        return (my, 0.0);
    }
    let sxx: f64 = points.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let sxy: f64 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let slope = if sxx > 1e-12 { sxy / sxx } else { 0.0 };
    (my - slope * mx, slope)
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    Some(if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    })
}

/// Bounding box of each letter index below `n` over the points kept.
fn boxes_of<'a>(n: usize, points: impl Iterator<Item = &'a PenPoint>) -> Vec<Option<Box2>> {
    let mut boxes: Vec<Option<Box2>> = vec![None; n];
    for p in points {
        let Some(slot) = boxes.get_mut(p.letter as usize) else {
            continue;
        };
        let b = slot.get_or_insert(Box2 {
            x0: p.x,
            y0: p.y,
            x1: p.x,
            y1: p.y,
        });
        b.x0 = b.x0.min(p.x);
        b.x1 = b.x1.max(p.x);
        b.y0 = b.y0.min(p.y);
        b.y1 = b.y1.max(p.y);
    }
    boxes
}

impl Geometry {
    /// `None` when the text has no body letter to set the body line.
    pub fn of(text: &str, points: &[PenPoint]) -> Option<Geometry> {
        let chars: Vec<char> = text.chars().collect();
        let boxes = boxes_of(chars.len(), points.iter());
        let body: Vec<Box2> = chars
            .iter()
            .zip(&boxes)
            .filter(|(c, _)| BODY.contains(**c))
            .filter_map(|(_, b)| *b)
            .collect();
        if body.is_empty() {
            return None;
        }
        let top = fit(&body.iter().map(|b| (b.cx(), b.y0)).collect::<Vec<_>>());
        let bottom = fit(&body.iter().map(|b| (b.cx(), b.y1)).collect::<Vec<_>>());
        // Only the body band (and a tenth of a body around it): loops above
        // and below cross their neighbours in coherent cursive.
        let core = boxes_of(
            chars.len(),
            points.iter().filter(|p| {
                let (t, b) = (Self::line(top, p.x), Self::line(bottom, p.x));
                let m = BAND * (b - t);
                (t - m..=b + m).contains(&p.y)
            }),
        );
        Some(Geometry {
            chars,
            boxes,
            core,
            top,
            bottom,
            body: body.len(),
        })
    }

    fn line(l: (f64, f64), x: f64) -> f64 {
        l.0 + l.1 * x
    }

    fn height(&self, x: f64) -> f64 {
        Self::line(self.bottom, x) - Self::line(self.top, x)
    }

    fn mean_height(&self) -> f64 {
        let xs: Vec<f64> = self.boxes.iter().flatten().map(Box2::cx).collect();
        let x = xs.iter().sum::<f64>() / xs.len().max(1) as f64;
        self.height(x)
    }

    pub fn overlap(&self) -> Option<f64> {
        let h = self.mean_height();
        if h <= 0.0 {
            return None;
        }
        let side = MIN_SIDE * h;
        let mut worst: Option<f64> = None;
        let mut word_start = 0;
        for j in 0..self.chars.len() {
            if self.chars[j].is_whitespace() {
                word_start = j + 1;
                continue;
            }
            if !checked(self.chars[j]) {
                continue;
            }
            let Some(bj) = self.core[j] else { continue };
            let bj = bj.widened(side);
            for i in word_start..j.saturating_sub(1) {
                if !checked(self.chars[i]) {
                    continue;
                }
                let Some(bi) = self.core[i] else { continue };
                let bi = bi.widened(side);
                let v = bi.intersection(&bj) / bi.area().min(bj.area());
                worst = Some(worst.map_or(v, |w: f64| w.max(v)));
            }
        }
        worst
    }

    pub fn body_cv(&self) -> Option<f64> {
        if self.body < 3 {
            return None;
        }
        let hs: Vec<f64> = self
            .chars
            .iter()
            .zip(&self.boxes)
            .filter(|(c, _)| BODY.contains(**c))
            .filter_map(|(_, b)| b.map(|b| b.y1 - b.y0))
            .collect();
        let n = hs.len() as f64;
        let mean = hs.iter().sum::<f64>() / n;
        let sd = (hs.iter().map(|h| (h - mean).powi(2)).sum::<f64>() / n).sqrt();
        (mean > 0.0).then_some(sd / mean)
    }

    /// Median extent above the top line (`up`) or below the bottom line, in
    /// body heights, over the letters of `set`.
    fn extent(&self, set: &str, up: bool) -> Option<f64> {
        let v = self
            .chars
            .iter()
            .zip(&self.boxes)
            .filter(|(c, _)| set.contains(**c))
            .filter_map(|(_, b)| *b)
            .filter_map(|b| {
                let h = self.height(b.cx());
                (h > 0.0).then(|| {
                    if up {
                        (Self::line(self.top, b.cx()) - b.y0) / h
                    } else {
                        (b.y1 - Self::line(self.bottom, b.cx())) / h
                    }
                })
            })
            .collect();
        median(v)
    }

    pub fn ascender(&self) -> Option<f64> {
        self.extent(ASCENDERS, true)
    }

    pub fn descender(&self) -> Option<f64> {
        self.extent(DESCENDERS, false)
    }
}

/// The engine stretches only what lies beyond a quarter body.
const QUARTER: f64 = 0.25;

/// Ratio of a styled extent beyond a quarter body to the neutral one,
/// over the profile's stretch.
fn relative(styled: Option<f64>, neutral: Option<f64>, stretch: f64) -> Option<f64> {
    match (styled, neutral) {
        (Some(s), Some(n)) if n - QUARTER > 0.1 && stretch > 0.0 => {
            Some((s - QUARTER).max(0.0) / (n - QUARTER) / stretch)
        }
        _ => None,
    }
}

/// Geometric measures of a sample: `points` as laid out; for a styled
/// writer, `neutral` is the same text, seed and writer laid out with the
/// neutral profile and `stretch` the profile's (ascender, descender).
pub fn measure(
    text: &str,
    points: &[PenPoint],
    neutral: Option<(&[PenPoint], (f64, f64))>,
) -> Measures {
    let Some(g) = Geometry::of(text, points) else {
        return Measures::default();
    };
    let (ascender, descender) = match neutral.and_then(|(p, s)| Some((Geometry::of(text, p)?, s))) {
        Some((n, (up, down))) => (
            relative(g.ascender(), n.ascender(), up),
            relative(g.descender(), n.descender(), down),
        ),
        None => (None, None),
    };
    Measures {
        overlap: g.overlap(),
        body_cv: g.body_cv(),
        ascender,
        descender,
        read_cer: None,
    }
}

/// Character error rate of `read` against `text`.
pub fn cer(text: &str, read: &str) -> f64 {
    let truth: Vec<char> = text.chars().collect();
    let hyp: Vec<char> = read.chars().collect();
    inkcommons_recognizer::metrics::edit_distance(&truth, &hyp) as f64 / truth.len().max(1) as f64
}

/// Outcome of the checks for one sample.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    /// Failed checks of every rejected attempt, in order.
    pub rejected: Vec<Vec<&'static str>>,
    /// No attempt passed: the sample falls back (see inksynth generate).
    pub fallback: bool,
    pub measures: Measures,
}

impl Outcome {
    pub fn record(&self) -> Value {
        json!({ "attempts": self.rejected.len() + 1, "rejected": self.rejected,
                "fallback": self.fallback, "measures": self.measures })
    }
}

/// Counts over a corpus, for its manifest.
#[derive(Debug, Default)]
pub struct Tally {
    samples: usize,
    regenerated: usize,
    attempts_rejected: usize,
    fallbacks: usize,
    by_check: [usize; CHECKS.len()],
}

impl Tally {
    pub fn add(&mut self, o: &Outcome) {
        self.samples += 1;
        self.regenerated += usize::from(!o.rejected.is_empty());
        self.attempts_rejected += o.rejected.len();
        self.fallbacks += usize::from(o.fallback);
        for failed in &o.rejected {
            for (k, name) in CHECKS.iter().enumerate() {
                self.by_check[k] += usize::from(failed.contains(name));
            }
        }
    }

    pub fn record(&self, t: &Thresholds, model_sha256: &str) -> Value {
        let by: serde_json::Map<String, Value> = CHECKS
            .iter()
            .zip(self.by_check)
            .map(|(n, c)| (n.to_string(), json!(c)))
            .collect();
        json!({
            "thresholds": t, "read_model_sha256": model_sha256,
            "samples": self.samples, "regenerated": self.regenerated,
            "rejection_rate": self.regenerated as f64 / self.samples.max(1) as f64,
            "attempts_rejected": self.attempts_rejected, "fallbacks": self.fallbacks,
            "rejected_attempts_by_check": by,
            "method": "crates/synth/src/coherence.rs",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letter(points: &mut Vec<PenPoint>, index: u32, x: f64, top: f64, bottom: f64) {
        for (dx, y) in [(0.0, bottom), (0.2, top), (0.4, bottom)] {
            points.push(PenPoint {
                x: x + dx,
                y,
                letter: index,
                pen_down: 1,
                ..PenPoint::default()
            });
        }
    }

    /// "mal" written with a body from y = 0 to y = 1 and an `l` reaching 2.5
    /// above the top line.
    fn word(shift_l: f64) -> Vec<PenPoint> {
        let mut p = Vec::new();
        letter(&mut p, 0, 0.0, 0.0, 1.0);
        letter(&mut p, 1, 0.5, 0.0, 1.0);
        letter(&mut p, 2, 1.0 - shift_l, -2.5, 1.0);
        p
    }

    #[test]
    fn coherent_ink_passes() {
        let t = Thresholds {
            max_overlap: 0.3,
            max_body_cv: 0.3,
            ascender: [0.5, 2.0],
            descender: [0.5, 2.0],
            max_read_cer: 0.5,
            max_attempts: 4,
        };
        let points = word(0.0);
        let m = measure("mal", &points, Some((&points, (1.0, 1.0))));
        assert_eq!(m.overlap, Some(0.0));
        assert!((m.ascender.unwrap() - 1.0).abs() < 1e-9);
        assert!(m.failed(&t).is_empty(), "{m:?}");
    }

    #[test]
    fn overlapping_letters_fail() {
        // The second m drawn over the first: two letters apart, same place.
        let mut p = Vec::new();
        letter(&mut p, 0, 0.0, 0.0, 1.0);
        letter(&mut p, 1, 0.5, 0.0, 1.0);
        letter(&mut p, 2, 0.05, 0.0, 1.0);
        let m = measure("mam", &p, None);
        assert!(m.overlap.unwrap() > 0.8, "{m:?}");
    }

    #[test]
    fn a_wrong_stretch_fails() {
        let points = word(0.0);
        let mut tall = points.clone();
        // Stretched three times beyond a quarter body, as the engine does.
        for p in tall.iter_mut().filter(|p| p.letter == 2 && p.y < -QUARTER) {
            p.y = -QUARTER + (p.y + QUARTER) * 3.0;
        }
        let m = measure("mal", &tall, Some((&points, (1.0, 1.0))));
        assert!((m.ascender.unwrap() - 3.0).abs() < 1e-9, "{m:?}");
        // As asked by a profile stretching ascenders three times: passes.
        let m = measure("mal", &tall, Some((&points, (3.0, 1.0))));
        assert!((m.ascender.unwrap() - 1.0).abs() < 1e-9, "{m:?}");
    }

    #[test]
    fn tally_counts_rejections() {
        let mut tally = Tally::default();
        tally.add(&Outcome::default());
        tally.add(&Outcome {
            rejected: vec![vec!["overlap", "read_cer"]],
            ..Outcome::default()
        });
        let t = Thresholds {
            max_overlap: 0.3,
            max_body_cv: 0.3,
            ascender: [0.5, 2.0],
            descender: [0.5, 2.0],
            max_read_cer: 0.5,
            max_attempts: 4,
        };
        let r = tally.record(&t, "x");
        assert_eq!(r["rejection_rate"], 0.5);
        assert_eq!(r["rejected_attempts_by_check"]["overlap"], 1);
    }
}
