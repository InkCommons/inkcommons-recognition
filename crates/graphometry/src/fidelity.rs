// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! How close generated ink is to a real sample of the same text.
//!
//! Both lines are put in the same frame: x-height units from their own
//! measures, baseline from the bottoms of body letters, slant removed. Each
//! letter is then resampled by arc length and compared with dynamic time
//! warping (DTW). The mean distance per letter is in x-heights: 0 for the
//! same shapes, larger the farther apart. Line measures are compared too.
use crate::style::{measure_line, AlignedLine, LineStyle, StyleError};

/// Points per letter for the comparison.
const POINTS: usize = 32;
const BODY: &str = "acemnorsuvwxz";

/// One measure of both lines.
#[derive(Clone, Debug, PartialEq)]
pub struct Delta {
    pub name: &'static str,
    pub real: Option<f64>,
    pub generated: Option<f64>,
}

impl Delta {
    /// Generated minus real, when both exist.
    pub fn difference(&self) -> Option<f64> {
        Some(self.generated? - self.real?)
    }
}

/// Fidelity of a generated line to a real line of the same text.
#[derive(Clone, Debug, PartialEq)]
pub struct Fidelity {
    /// Letters drawn in both lines.
    pub letters: usize,
    /// Mean DTW distance per letter, in x-heights.
    pub dtw: Option<f64>,
    /// DTW distance of each character, when drawn in both lines.
    pub per_letter: Vec<Option<f64>>,
    /// Line measures of both.
    pub measures: Vec<Delta>,
}

type P = (f64, f64);
/// A line measure by name.
type Pick = fn(&LineStyle) -> Option<f64>;

/// Letters of a line in the common frame, by character index.
fn letters(line: &AlignedLine<'_>, style: &LineStyle) -> Vec<Vec<P>> {
    let n = line.text.chars().count();
    let chars: Vec<char> = line.text.chars().collect();
    let mut raw: Vec<Vec<P>> = vec![Vec::new(); n];
    for (stroke, idx) in line.ink.strokes.iter().zip(line.letters) {
        for (p, &i) in stroke.points.iter().zip(idx) {
            if let Some(v) = raw.get_mut(i as usize) {
                v.push((f64::from(p.x), f64::from(p.y)));
            }
        }
    }
    // Baseline: median bottom (largest y, y down) of body letters, else of all.
    let bottoms = |filter: &dyn Fn(usize) -> bool| {
        let mut b: Vec<f64> = raw
            .iter()
            .enumerate()
            .filter(|(i, v)| !v.is_empty() && filter(*i))
            .map(|(_, v)| v.iter().map(|p| p.1).fold(f64::MIN, f64::max))
            .collect();
        b.sort_by(f64::total_cmp);
        b.get(b.len() / 2).copied()
    };
    let base = bottoms(&|i| BODY.contains(chars[i].to_ascii_lowercase()))
        .or_else(|| bottoms(&|_| true))
        .unwrap_or(0.0);
    let xh = style.x_height.filter(|h| *h > 0.0).unwrap_or(1.0);
    let slant = style.slant.unwrap_or(0.0);
    raw.into_iter()
        .map(|v| {
            let up: Vec<P> = v
                .iter()
                .map(|&(x, y)| {
                    let y = (base - y) / xh;
                    (x / xh - slant * y, y)
                })
                .collect();
            let left = up.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
            resample(&up.iter().map(|p| (p.0 - left, p.1)).collect::<Vec<_>>())
        })
        .collect()
}

/// Points at equal arc length; empty stays empty.
fn resample(v: &[P]) -> Vec<P> {
    if v.len() < 2 {
        return if v.is_empty() {
            Vec::new()
        } else {
            vec![v[0]; POINTS]
        };
    }
    let mut arc = vec![0.0];
    for w in v.windows(2) {
        arc.push(arc.last().unwrap() + (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1));
    }
    let total = *arc.last().unwrap();
    if total <= 0.0 {
        return vec![v[0]; POINTS];
    }
    let mut j = 0;
    (0..POINTS)
        .map(|k| {
            let s = total * k as f64 / (POINTS - 1) as f64;
            while j + 2 < arc.len() && arc[j + 1] < s {
                j += 1;
            }
            let t = ((s - arc[j]) / (arc[j + 1] - arc[j]).max(1e-12)).clamp(0.0, 1.0);
            (
                v[j].0 + t * (v[j + 1].0 - v[j].0),
                v[j].1 + t * (v[j + 1].1 - v[j].1),
            )
        })
        .collect()
}

/// DTW distance, normalised by the length of both sequences.
pub fn dtw(a: &[P], b: &[P]) -> f64 {
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![f64::INFINITY; m + 1]; n + 1];
    d[0][0] = 0.0;
    for i in 1..=n {
        for j in 1..=m {
            let c = (a[i - 1].0 - b[j - 1].0).hypot(a[i - 1].1 - b[j - 1].1);
            d[i][j] = c + d[i - 1][j].min(d[i][j - 1]).min(d[i - 1][j - 1]);
        }
    }
    d[n][m] / (n + m) as f64
}

/// Compare a generated line with a real line of the same text.
pub fn compare(
    real: &AlignedLine<'_>,
    generated: &AlignedLine<'_>,
) -> Result<Fidelity, StyleError> {
    let (rs, gs) = (measure_line(real)?, measure_line(generated)?);
    let (rl, gl) = (letters(real, &rs), letters(generated, &gs));
    let per_letter: Vec<Option<f64>> = rl
        .iter()
        .zip(&gl)
        .map(|(a, b)| (!a.is_empty() && !b.is_empty()).then(|| dtw(a, b)))
        .collect();
    let distances: Vec<f64> = per_letter.iter().flatten().copied().collect();
    let deg = |s: &LineStyle| s.slant.map(|v| v.atan().to_degrees());
    let pick: [(&'static str, Pick); 6] = [
        ("ascender_ratio", |s| s.ascender_ratio),
        ("descender_ratio", |s| s.descender_ratio),
        ("letter_width", |s| s.letter_width),
        ("word_gap", |s| s.word_gap),
        ("height_cv", |s| s.height_cv),
        ("connection_rate", |s| s.connection_rate),
    ];
    let mut measures = vec![Delta {
        name: "slant_deg",
        real: deg(&rs),
        generated: deg(&gs),
    }];
    measures.extend(pick.iter().map(|(name, f)| Delta {
        name,
        real: f(&rs),
        generated: f(&gs),
    }));
    Ok(Fidelity {
        letters: distances.len(),
        dtw: (!distances.is_empty())
            .then(|| distances.iter().sum::<f64>() / distances.len() as f64),
        per_letter,
        measures,
    })
}
