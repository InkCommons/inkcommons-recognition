// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Align known text to ink, one character index per point (ADR 0043).
//! Shared by graphometry and the gesture comparison, so it lives here and
//! builds for WebAssembly.
//!
//! The CTC line model's forced alignment comes first. When it fails or its
//! confidence is below the thresholds, a strict stroke-gap segmentation is
//! tried: it applies only when every character is one stroke, in writing
//! order, with horizontally separate strokes. Otherwise the sample is
//! rejected: an alignment is never guessed.
use crate::{CtcRecognizer, Ink, Span};

/// Acceptance thresholds of a CTC alignment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thresholds {
    /// Lowest mean per-frame log-probability margin (at most 0).
    pub frame_margin: f32,
    /// Lowest mean probability of any non-space character over its frames.
    pub character: f32,
}

impl Default for Thresholds {
    /// Calibrated on synthetic Cursive ink, see
    /// `eval/reports/graphometry-alignment.md`.
    fn default() -> Self {
        Self {
            frame_margin: -0.15,
            character: 0.05,
        }
    }
}

/// How the characters were placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Ctc,
    StrokeGaps,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ctc => "ctc",
            Self::StrokeGaps => "stroke-gaps",
        }
    }
}

/// An accepted alignment: one character index (into the text's Unicode
/// scalars) per point, stroke by stroke.
#[derive(Clone, Debug, PartialEq)]
pub struct Aligned {
    pub letters: Vec<Vec<u32>>,
    pub method: Method,
    /// CTC only: the frame margin and the weakest character probability.
    pub frame_margin: Option<f32>,
    pub weakest: Option<f32>,
}

/// Why a sample was not aligned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rejection {
    /// The model could not align the text (unknown character, too few frames…)
    /// and the strokes do not separate the characters.
    Failed,
    /// The model aligned it with too little confidence, and the strokes do not
    /// separate the characters.
    LowConfidence,
}

impl Rejection {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Failed => "failed",
            Self::LowConfidence => "low_confidence",
        }
    }
}

/// Character index of every point from dense character spans. A point shared
/// by two spans goes to the later character; a whitespace span only takes
/// points no letter covers. Points no span covers take the index of the
/// previous point of the stroke (or the next one at a stroke start).
pub fn letters_from_spans(ink: &Ink, spans: &[Span], text: &str) -> Option<Vec<Vec<u32>>> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<Vec<Option<u32>>> = ink
        .strokes
        .iter()
        .map(|s| vec![None; s.points.len()])
        .collect();
    for pass in [true, false] {
        for span in spans {
            let c = span.chars.start;
            let space = chars.get(c as usize)?.is_whitespace();
            if space != pass {
                continue;
            }
            for r in &span.ink {
                let stroke = out.get_mut(r.stroke as usize)?;
                for slot in stroke.get_mut(r.start as usize..r.end as usize)? {
                    if !space || slot.is_none() {
                        *slot = Some(c);
                    }
                }
            }
        }
    }
    let mut result = Vec::with_capacity(out.len());
    for stroke in out {
        if stroke.is_empty() {
            result.push(Vec::new());
            continue;
        }
        let mut last = stroke.iter().flatten().next().copied()?;
        result.push(
            stroke
                .into_iter()
                .map(|p| {
                    last = p.unwrap_or(last);
                    last
                })
                .collect(),
        );
    }
    Some(result)
}

/// One stroke per non-space character, in writing order, with horizontal
/// extents that do not overlap: each stroke is then its character.
pub fn stroke_gaps(ink: &Ink, text: &str) -> Option<Vec<Vec<u32>>> {
    let letters: Vec<u32> = text
        .chars()
        .enumerate()
        .filter(|(_, c)| !c.is_whitespace())
        .map(|(i, _)| i as u32)
        .collect();
    if letters.is_empty() || ink.strokes.len() != letters.len() {
        return None;
    }
    let mut previous_right = f32::NEG_INFINITY;
    for s in &ink.strokes {
        let (left, right) = s
            .points
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), p| {
                (a.min(p.x), b.max(p.x))
            });
        if !(left.is_finite() && right.is_finite()) || left <= previous_right {
            return None;
        }
        previous_right = right;
    }
    Some(
        ink.strokes
            .iter()
            .zip(&letters)
            .map(|(s, &c)| vec![c; s.points.len()])
            .collect(),
    )
}

/// Align `text` to `ink` with the model, or with the stroke-gap fallback.
/// A text of several lines (`\n`) is aligned line by line ([`align_lines`]).
pub fn align(
    model: &CtcRecognizer,
    ink: &Ink,
    text: &str,
    thresholds: Thresholds,
) -> Result<Aligned, Rejection> {
    if text.contains('\n') {
        return align_lines(ink, text, |ink, line| {
            align_one(model, ink, line, thresholds)
        });
    }
    align_one(model, ink, text, thresholds)
}

/// Align a text of several lines: the ink is cut into text lines
/// ([`crate::lines::segment_lines`]), each aligned to its line of text by
/// `one`, and the indices are put back into the whole text. The sample is
/// rejected (`Failed`) when the ink does not have as many lines as the text
/// has non-empty lines, and when any line is rejected.
pub fn align_lines(
    ink: &Ink,
    text: &str,
    mut one: impl FnMut(&Ink, &str) -> Result<Aligned, Rejection>,
) -> Result<Aligned, Rejection> {
    // Non-empty lines of text with the index of their first character.
    let mut lines: Vec<(u32, &str)> = Vec::new();
    let mut offset = 0u32;
    for line in text.split('\n') {
        if !line.trim().is_empty() {
            lines.push((offset, line));
        }
        offset += line.chars().count() as u32 + 1;
    }
    let found = crate::lines::segment_lines(ink);
    if found.len() != lines.len() {
        return Err(Rejection::Failed);
    }
    let mut letters: Vec<Vec<u32>> = ink.strokes.iter().map(|_| Vec::new()).collect();
    let (mut method, mut margin, mut weakest) = (Method::Ctc, None::<f32>, None::<f32>);
    for (segment, (offset, line)) in found.iter().zip(&lines) {
        let part = Ink {
            strokes: segment
                .strokes
                .iter()
                .map(|&s| ink.strokes[s as usize].clone())
                .collect(),
        };
        let aligned = one(&part, line)?;
        for (&s, l) in segment.strokes.iter().zip(aligned.letters) {
            letters[s as usize] = l.into_iter().map(|c| c + offset).collect();
        }
        if aligned.method == Method::StrokeGaps {
            method = Method::StrokeGaps;
        }
        let low = |a: Option<f32>, b: Option<f32>| match (a, b) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        margin = low(margin, aligned.frame_margin);
        weakest = low(weakest, aligned.weakest);
    }
    Ok(Aligned {
        letters,
        method,
        frame_margin: margin,
        weakest,
    })
}

/// Align one line of text.
fn align_one(
    model: &CtcRecognizer,
    ink: &Ink,
    text: &str,
    thresholds: Thresholds,
) -> Result<Aligned, Rejection> {
    let fallback = |rejection: Rejection| {
        stroke_gaps(ink, text)
            .map(|letters| Aligned {
                letters,
                method: Method::StrokeGaps,
                frame_margin: None,
                weakest: None,
            })
            .ok_or(rejection)
    };
    let Ok(forced) = model.force_align(ink, text) else {
        return fallback(Rejection::Failed);
    };
    let Some(confidence) = forced.confidence else {
        return fallback(Rejection::Failed);
    };
    let weakest = text
        .chars()
        .zip(&confidence.characters)
        .filter(|(c, _)| !c.is_whitespace())
        .map(|(_, p)| *p)
        .fold(f32::INFINITY, f32::min);
    if !(confidence.frame_margin >= thresholds.frame_margin && weakest >= thresholds.character) {
        return fallback(Rejection::LowConfidence);
    }
    let Some(letters) = letters_from_spans(ink, &forced.spans, text) else {
        return fallback(Rejection::Failed);
    };
    Ok(Aligned {
        letters,
        method: Method::Ctc,
        frame_margin: Some(confidence.frame_margin),
        weakest: Some(weakest),
    })
}

/// Share of points whose character index matches the reference.
pub fn point_accuracy(found: &[Vec<u32>], truth: &[Vec<u32>]) -> Option<f64> {
    let (mut hit, mut total) = (0usize, 0usize);
    if found.len() != truth.len() {
        return None;
    }
    for (a, b) in found.iter().zip(truth) {
        if a.len() != b.len() {
            return None;
        }
        hit += a.iter().zip(b).filter(|(x, y)| x == y).count();
        total += a.len();
    }
    (total > 0).then_some(hit as f64 / total as f64)
}
