// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Page measures of a multi-line sample (ADR 0043, section 3.7).
//!
//! A sample whose text holds `\n` and whose points carry character indices
//! is a page: [`split_lines`] cuts it into one aligned line per text line,
//! and [`measure_page`] measures how the lines sit on the page. Lengths are
//! in x-heights of the page (the median x-height of its lines). The page
//! frame is the capture's: y down, lines from top to bottom, no rotation of
//! the page as a whole (each line keeps its own baseline angle).
use inkcommons_recognizer::{Ink, Point, Stroke};

use crate::style::{measure_line, AlignedLine, LineStyle, StyleError};

/// One text line of a page: its ink, a character index per point (into the
/// line's own text) and its text.
pub type PageLine = (Ink, Vec<Vec<u32>>, String);

/// Measures of one page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageStyle {
    /// Measures of each line, top to bottom.
    pub lines: Vec<LineStyle>,
    /// Baseline to baseline distance of consecutive lines, in x-heights.
    pub line_spacing: Vec<f64>,
    /// De-slanted start of each line right of the leftmost start, in x-heights.
    pub left_margin: Vec<f64>,
    /// Change of the line start per line down the page, in x-heights
    /// (least squares, from three lines; positive drifts right).
    pub margin_drift: Option<f64>,
    /// De-slanted ink width of each line, in x-heights.
    pub line_length: Vec<f64>,
    /// De-slanted end of each line left of the rightmost end, in x-heights.
    pub right_edge: Vec<f64>,
    /// Change of the line x-height per line down the page, over the page
    /// x-height (least squares, from three lines).
    pub size_drift: Option<f64>,
}

/// The lines of a page sample. `letters` index `text` (with its `\n`); a
/// point on a newline counts for the line before it. Empty lines are left
/// out. A text without `\n` gives one line.
pub fn split_lines(ink: &Ink, letters: &[Vec<u32>], text: &str) -> Vec<PageLine> {
    let chars: Vec<char> = text.chars().collect();
    // Line of each character and its index within the line.
    let (mut line_of, mut local) = (
        Vec::with_capacity(chars.len()),
        Vec::with_capacity(chars.len()),
    );
    let (mut line, mut start) = (0usize, 0usize);
    for (i, c) in chars.iter().enumerate() {
        line_of.push(line);
        local.push((i - start) as u32);
        if *c == '\n' {
            line += 1;
            start = i + 1;
        }
    }
    let texts: Vec<String> = text.split('\n').map(str::to_string).collect();
    let mut out: Vec<PageLine> = texts
        .iter()
        .map(|t| (Ink::default(), Vec::new(), t.clone()))
        .collect();
    for (stroke, l) in ink.strokes.iter().zip(letters) {
        // A stroke is cut where it moves to another line (rare).
        let mut current: Option<usize> = None;
        for (p, &c) in stroke.points.iter().zip(l) {
            let Some(&k) = line_of.get(c as usize) else {
                continue;
            };
            let idx = local[c as usize].min(texts[k].chars().count().saturating_sub(1) as u32);
            if current != Some(k) {
                out[k].0.strokes.push(Stroke { points: Vec::new() });
                out[k].1.push(Vec::new());
                current = Some(k);
            }
            out[k].0.strokes.last_mut().unwrap().points.push(*p);
            out[k].1.last_mut().unwrap().push(idx);
        }
    }
    out.retain(|(ink, _, text)| !ink.strokes.is_empty() && !text.trim().is_empty());
    out
}

/// Least-squares slope of y over x.
fn slope(points: &[(f64, f64)]) -> Option<f64> {
    let m = points.len() as f64;
    let (mx, my) = (
        points.iter().map(|p| p.0).sum::<f64>() / m,
        points.iter().map(|p| p.1).sum::<f64>() / m,
    );
    let sxx: f64 = points.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let sxy: f64 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    (sxx > 0.0).then_some(sxy / sxx)
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    v.retain(|x| x.is_finite());
    v.sort_by(f64::total_cmp);
    (!v.is_empty()).then(|| v[v.len() / 2])
}

/// Body letters whose bottom is the baseline (as in the line measures).
const BODY: &str = "acemnorsuvwxz";

/// Where a line sits: its measures, x-height, baseline height (median
/// bottom of its body letters, y down) and the de-slanted start and end of
/// its ink.
pub(crate) struct Frame {
    pub style: LineStyle,
    pub x_height: f64,
    pub base: f64,
    pub start: f64,
    pub end: f64,
}

/// The [Frame] of one aligned line; None without an x-height or a body letter.
pub(crate) fn frame(
    ink: &Ink,
    letters: &[Vec<u32>],
    text: &str,
) -> Result<Option<Frame>, StyleError> {
    let style = measure_line(&AlignedLine { ink, letters, text })?;
    let Some(x_height) = style.x_height else {
        return Ok(None);
    };
    let chars: Vec<char> = text.chars().collect();
    let mut bottoms = vec![f64::NEG_INFINITY; chars.len()];
    for (s, l) in ink.strokes.iter().zip(letters) {
        for (p, &c) in s.points.iter().zip(l) {
            if let Some(b) = bottoms.get_mut(c as usize) {
                *b = b.max(f64::from(p.y));
            }
        }
    }
    let base = median(
        bottoms
            .iter()
            .zip(&chars)
            .filter(|(b, c)| b.is_finite() && BODY.contains(**c))
            .map(|(b, _)| *b)
            .collect(),
    );
    let Some(base) = base else {
        return Ok(None);
    };
    let shear = style.slant.unwrap_or(0.0);
    let xs = ink
        .strokes
        .iter()
        .flat_map(|s| &s.points)
        .map(|p: &Point| f64::from(p.x) + shear * (f64::from(p.y) - base));
    let (start, end) = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |r, x| {
        (r.0.min(x), r.1.max(x))
    });
    Ok(Some(Frame {
        style,
        x_height,
        base,
        start,
        end,
    }))
}

/// Measures of a page from its lines, top to bottom (as [`split_lines`]
/// gives them). Lines without an x-height are left out; at least two lines
/// are needed for the page measures.
pub fn measure_page(lines: &[PageLine]) -> Result<PageStyle, StyleError> {
    let mut out = PageStyle::default();
    // Per line: x-height, baseline height (median body bottom), and the
    // de-slanted start and end of its ink.
    let mut placed: Vec<(f64, f64, f64, f64)> = Vec::new();
    for (ink, letters, text) in lines {
        let Some(f) = frame(ink, letters, text)? else {
            continue;
        };
        placed.push((f.x_height, f.base, f.start, f.end));
        out.lines.push(f.style);
    }
    if placed.len() < 2 {
        return Ok(out);
    }
    let xh = median(placed.iter().map(|p| p.0).collect()).unwrap_or(1.0);
    let leftmost = placed.iter().map(|p| p.2).fold(f64::INFINITY, f64::min);
    let rightmost = placed.iter().map(|p| p.3).fold(f64::NEG_INFINITY, f64::max);
    out.line_spacing = placed.windows(2).map(|w| (w[1].1 - w[0].1) / xh).collect();
    out.left_margin = placed.iter().map(|p| (p.2 - leftmost) / xh).collect();
    out.line_length = placed.iter().map(|p| (p.3 - p.2) / xh).collect();
    out.right_edge = placed.iter().map(|p| (rightmost - p.3) / xh).collect();
    if placed.len() >= 3 {
        let starts: Vec<(f64, f64)> = placed
            .iter()
            .enumerate()
            .map(|(k, p)| (k as f64, p.2 / xh))
            .collect();
        out.margin_drift = slope(&starts);
        let sizes: Vec<(f64, f64)> = placed
            .iter()
            .enumerate()
            .map(|(k, p)| (k as f64, p.0 / xh))
            .collect();
        out.size_drift = slope(&sizes);
    }
    Ok(out)
}
