// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Whether a line of ink holds together on its own: consecutive letters do
//! not pile up, body letters keep one size, ascenders and descenders keep
//! their proportions.
//!
//! Overlap is measured on a grid of [`CELL`] x-heights: each letter's ink is
//! drawn with a brush of about one cell, and the cells inked by both of two
//! consecutive letters are counted. Marks (dots, bars, accents: the short
//! extra runs of a letter) are left out, and so is the neighbourhood of the
//! point where the pen goes on from one letter into the next, where joined
//! letters touch by design. The line's stroke tremor and its letter
//! boundaries (joined or lifted) are kept for comparison with a profile.
use std::collections::BTreeSet;

use crate::style::{measure_line, AlignedLine, StyleError};

/// Grid cell, in x-heights.
pub const CELL: f64 = 0.05;
/// Overlap of two consecutive letters above which they count as piled up,
/// in square x-heights (a little more than one stroke crossing).
pub const OVERLAP_TOLERANCE: f64 = 0.05;
/// Radius around a join left out of the overlap, in x-heights.
const JOIN_RADIUS: f64 = 0.25;
/// A letter's extra run shorter than this is a mark, in x-heights.
const MARK_LENGTH: f64 = 0.8;

type P = (f64, f64);

/// Coherence measures of one line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Coherence {
    /// Pairs of consecutive letters with ink.
    pub pairs: usize,
    /// Pairs whose overlap is above [`OVERLAP_TOLERANCE`].
    pub overlapping: usize,
    /// Largest overlap of one pair, in square x-heights.
    pub worst_overlap: f64,
    /// Mean overlap per pair, in square x-heights.
    pub mean_overlap: f64,
    /// Character index of the first letter of each pair above the tolerance,
    /// with its overlap.
    pub piled: Vec<(usize, f64)>,
    /// Robust coefficient of variation of body-letter heights.
    pub x_height_cv: Option<f64>,
    /// Median extent of b h k l over the x-height.
    pub ascender_ratio: Option<f64>,
    /// Median extent of g p q y over the x-height, minus one.
    pub descender_ratio: Option<f64>,
    /// Letters m and n checked for their arches.
    pub arch_letters: usize,
    /// Character index, expected and found arch count of each m or n whose
    /// arches do not match (n has 2, m has 3).
    pub arch_mismatches: Vec<(usize, usize, usize)>,
    /// Stroke tremor of the line ([`crate::style::tremor`], median over
    /// its longer strokes).
    pub tremor: Option<f64>,
    /// Each boundary between two consecutive letters of a word, as in the
    /// profile's joins: the two letters and whether one stroke goes on from
    /// the first into the second.
    pub boundaries: Vec<(char, char, bool)>,
}

/// Arches of a path in the line frame (y up, x-heights): climbs above 0.65
/// after being below 0.35 or at the start.
pub fn arches(path: &[(f64, f64)]) -> usize {
    let (mut count, mut low) = (0, true);
    for p in path {
        if low && p.1 > 0.65 {
            count += 1;
            low = false;
        } else if p.1 < 0.35 {
            low = true;
        }
    }
    count
}

const BODY: &str = "acemnorsuvwxz";

/// Runs of each character: (points, part of a longer stroke going on into
/// the next character).
fn runs(line: &AlignedLine<'_>, n: usize) -> (Vec<Vec<Vec<P>>>, Vec<P>) {
    let mut out: Vec<Vec<Vec<P>>> = vec![Vec::new(); n];
    let mut joins = Vec::new();
    for (stroke, idx) in line.ink.strokes.iter().zip(line.letters) {
        let mut current: Option<(usize, Vec<P>)> = None;
        for (p, &i) in stroke.points.iter().zip(idx) {
            let q = (f64::from(p.x), f64::from(p.y));
            let i = i as usize;
            match &mut current {
                Some((c, run)) if *c == i => run.push(q),
                _ => {
                    if let Some((c, run)) = current.take() {
                        joins.push(q);
                        if c < n {
                            out[c].push(run);
                        }
                    }
                    current = Some((i, vec![q]));
                }
            }
        }
        if let Some((c, run)) = current {
            if c < n {
                out[c].push(run);
            }
        }
    }
    (out, joins)
}

fn length(run: &[P]) -> f64 {
    run.windows(2)
        .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
        .sum()
}

/// Cells inked by the runs, with a brush of one cell around each sample.
fn cells(runs: &[&Vec<P>], xh: f64, joins: &[P]) -> BTreeSet<(i64, i64)> {
    let mut set = BTreeSet::new();
    let step = CELL * xh / 2.0;
    let near_join = |p: P| {
        joins
            .iter()
            .any(|j| (p.0 - j.0).hypot(p.1 - j.1) < JOIN_RADIUS * xh)
    };
    let mut put = |p: P| {
        if near_join(p) {
            return;
        }
        let (cx, cy) = (
            (p.0 / (CELL * xh)).floor() as i64,
            (p.1 / (CELL * xh)).floor() as i64,
        );
        for dx in -1..=1 {
            for dy in -1..=1 {
                set.insert((cx + dx, cy + dy));
            }
        }
    };
    for run in runs {
        if let Some(&first) = run.first() {
            put(first);
        }
        for w in run.windows(2) {
            let d = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
            let k = (d / step).ceil().max(1.0) as usize;
            for s in 1..=k {
                let t = s as f64 / k as f64;
                put((
                    w[0].0 + t * (w[1].0 - w[0].0),
                    w[0].1 + t * (w[1].1 - w[0].1),
                ));
            }
        }
    }
    set
}

/// Coherence of one line of ink with its letters.
pub fn measure(line: &AlignedLine<'_>) -> Result<Coherence, StyleError> {
    let style = measure_line(line)?;
    let xh = style.x_height.filter(|h| *h > 0.0).unwrap_or(1.0);
    let chars: Vec<char> = line.text.chars().collect();
    let (runs, joins) = runs(line, chars.len());
    // The main ink of each letter: its runs, marks left out.
    let main: Vec<Vec<&Vec<P>>> = runs
        .iter()
        .map(|rs| {
            let longest = rs.iter().map(|r| length(r)).fold(0.0, f64::max);
            rs.iter()
                .filter(|r| {
                    let l = length(r);
                    l >= longest || l >= MARK_LENGTH * xh
                })
                .collect()
        })
        .collect();
    let inked: Vec<BTreeSet<(i64, i64)>> = main.iter().map(|m| cells(m, xh, &joins)).collect();
    let mut overlaps = Vec::new();
    for i in 0..chars.len().saturating_sub(1) {
        if chars[i].is_whitespace() || chars[i + 1].is_whitespace() {
            continue;
        }
        if main[i].is_empty() || main[i + 1].is_empty() {
            continue;
        }
        let shared = inked[i].intersection(&inked[i + 1]).count();
        overlaps.push((i, shared as f64 * CELL * CELL));
    }
    // Baseline: median bottom (largest y, y down) of body letters.
    let mut bottoms: Vec<f64> = main
        .iter()
        .enumerate()
        .filter(|(i, m)| !m.is_empty() && BODY.contains(chars[*i]))
        .map(|(_, m)| {
            m.iter()
                .flat_map(|r| r.iter())
                .map(|p| p.1)
                .fold(f64::MIN, f64::max)
        })
        .collect();
    bottoms.sort_by(f64::total_cmp);
    let base = bottoms.get(bottoms.len() / 2).copied();
    let mut arch_letters = 0;
    let mut arch_mismatches = Vec::new();
    if let Some(base) = base {
        for (i, &c) in chars.iter().enumerate() {
            let expected = match c {
                'n' => 2,
                'm' => 3,
                _ => continue,
            };
            if main[i].is_empty() {
                continue;
            }
            let path: Vec<(f64, f64)> = main[i]
                .iter()
                .flat_map(|r| r.iter())
                .map(|p| (p.0 / xh, (base - p.1) / xh))
                .collect();
            arch_letters += 1;
            let found = arches(&path);
            if found != expected {
                arch_mismatches.push((i, expected, found));
            }
        }
    }
    let mut boundaries = Vec::new();
    for i in 0..chars.len().saturating_sub(1) {
        let (a, b) = (chars[i], chars[i + 1]);
        if !a.is_alphabetic() || !b.is_alphabetic() {
            continue;
        }
        let joined = line.letters.iter().any(|l| {
            l.windows(2)
                .any(|w| w[0] as usize == i && w[1] as usize == i + 1)
        });
        boundaries.push((a, b, joined));
    }
    let pairs = overlaps.len();
    let piled: Vec<(usize, f64)> = overlaps
        .iter()
        .copied()
        .filter(|&(_, o)| o > OVERLAP_TOLERANCE)
        .collect();
    Ok(Coherence {
        pairs,
        overlapping: piled.len(),
        worst_overlap: overlaps.iter().map(|o| o.1).fold(0.0, f64::max),
        mean_overlap: if pairs == 0 {
            0.0
        } else {
            overlaps.iter().map(|o| o.1).sum::<f64>() / pairs as f64
        },
        piled,
        x_height_cv: style.height_cv,
        ascender_ratio: style.ascender_ratio,
        descender_ratio: style.descender_ratio,
        arch_letters,
        arch_mismatches,
        tremor: style.tremor,
        boundaries,
    })
}
