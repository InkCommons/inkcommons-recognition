// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Style measurements of one aligned line of text (ADR 0043, section 2).
//!
//! Each point carries the index of the character it belongs to, in the
//! line's text, counted in Unicode scalars including spaces. Synthetic ink
//! has exact indices (truth spans); real ink needs a forced alignment, whose
//! errors become measurement noise. The y axis points down.
//!
//! Every value is a plain number or `None` when the line lacks what the
//! measurement needs (no body letter, no time channel, a single word).
//! Lengths are divided by the line's measured x-height, so the values do not
//! depend on the coordinate unit. Definitions are version 1.
use inkcommons_recognizer::Ink;

/// Definition version of every measurement in [`LineStyle`] and of the
/// profile built from them. 4: multi-line samples are measured line by line,
/// and the layout gains the line-scale shape and the page measures. 5: word
/// baseline offsets are measured around the bowed baseline. 6: letter
/// shapes keep only prominent tops and bottoms as landmarks, and lines gain
/// the stroke tremor. Profiles
/// of another version are recomputed, never pooled with these.
pub const STYLE_VERSION: u32 = 6;

/// Letters without ascender, descender or mark.
const BODY: &str = "acemnorsuvwxz";
/// Body letters whose top is the x-height: the points of r and s, and the
/// tail of a cursive z, reach past it. The x-height falls back to [BODY]
/// when a line has none of them.
const X_HEIGHT_LETTERS: &str = "acemnouvwx";
/// Ascender letters without marks: their extent gives the ascender ratio.
const ASCENDERS: &str = "bhkl";
/// Descender letters without marks: their extent gives the descender ratio.
const DESCENDERS: &str = "gpqy";
/// Round letters, before which some hands lift the pen.
const ROUNDS: &str = "acdgoqx";

/// One line of ink with a character index for every point.
pub struct AlignedLine<'a> {
    pub ink: &'a Ink,
    /// One entry per stroke, one index per point of that stroke.
    pub letters: &'a [Vec<u32>],
    pub text: &'a str,
}

/// Measurements of one line. See ADR 0043 for the catalogue.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineStyle {
    /// Median vertical extent of the body letters that end at the x-height
    /// (all body letters when the line has none of them), in source units.
    pub x_height: Option<f64>,
    /// Shear of downstrokes (positive leans right), in the baseline frame, from the length-weighted
    /// median of dx/dy over descending segments within 45° of vertical.
    pub slant: Option<f64>,
    /// Median extent of b h k l over the x-height.
    pub ascender_ratio: Option<f64>,
    /// Median extent of g p q y over the x-height, minus one.
    pub descender_ratio: Option<f64>,
    /// De-slanted ink width of a word per letter, over the x-height (median over words).
    pub letter_width: Option<f64>,
    /// Gap between de-slanted boxes of consecutive words, over the x-height (median).
    pub word_gap: Option<f64>,
    /// Robust coefficient of variation of the heights of those letters (MAD over median).
    pub height_cv: Option<f64>,
    /// Standard deviation of body-letter bottoms around a fitted baseline, over the x-height.
    pub baseline_sd: Option<f64>,
    /// Angle of the fitted baseline in degrees, positive when it descends to
    /// the right (y down). Slant and widths are measured in the line's frame.
    pub baseline_angle: Option<f64>,
    /// Share of word-internal letter boundaries crossed without a pen lift.
    pub connection_rate: Option<f64>,
    /// Share of word-internal round letters that start a new stroke.
    pub lift_before_round: Option<f64>,
    /// Pen-down strokes longer than half an x-height, per word.
    pub strokes_per_word: Option<f64>,
    /// Share of b h k l whose part above 1.4 x-heights is wider than 0.15 x-height (a loop, not a stem).
    pub looped_ascenders: Option<f64>,
    /// Pen-down path length over pen-down time, in x-heights per second.
    pub speed: Option<f64>,
    /// Median pen-up time between strokes, in milliseconds.
    pub pause_ms: Option<f64>,
    /// Bow of the baseline: height of the middle of a parabola through the
    /// body-letter bottoms above its chord at the two ends of the ink, in
    /// x-heights
    /// (positive for an arch, negative for a sag), from four body letters.
    pub baseline_bow: Option<f64>,
    /// Standard deviation of the words' baselines (median body-letter
    /// bottom) around the fitted baseline (the bowed one from four body
    /// letters), in x-heights, from three words.
    pub word_offset_sd: Option<f64>,
    /// Change of body-letter height along the line, in x-heights per
    /// x-height of advance (least squares, from four letters).
    pub size_slope: Option<f64>,
    /// Micro-tremor: median over strokes at least [`TREMOR_MIN_LENGTH`]
    /// long of their path length over the length of the same path smoothed
    /// at [`TREMOR_SIGMA`], minus one ([`tremor`]).
    pub tremor: Option<f64>,
}

impl LineStyle {
    /// Names and values in a fixed order, for tables.
    pub fn fields(&self) -> [(&'static str, Option<f64>); 19] {
        [
            ("x_height", self.x_height),
            ("slant", self.slant),
            ("ascender_ratio", self.ascender_ratio),
            ("descender_ratio", self.descender_ratio),
            ("letter_width", self.letter_width),
            ("word_gap", self.word_gap),
            ("height_cv", self.height_cv),
            ("baseline_sd", self.baseline_sd),
            ("baseline_angle", self.baseline_angle),
            ("connection_rate", self.connection_rate),
            ("lift_before_round", self.lift_before_round),
            ("strokes_per_word", self.strokes_per_word),
            ("looped_ascenders", self.looped_ascenders),
            ("speed", self.speed),
            ("pause_ms", self.pause_ms),
            ("baseline_bow", self.baseline_bow),
            ("word_offset_sd", self.word_offset_sd),
            ("size_slope", self.size_slope),
            ("tremor", self.tremor),
        ]
    }
}

/// Why a line cannot be measured at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StyleError {
    /// `letters` does not have one index per point.
    AlignmentShape,
    /// A character index is outside the text.
    IndexOutOfText,
    NonFinite,
}

fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let n = values.len();
    Some(if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2.0
    })
}

fn weighted_median(values: &mut [(f64, f64)]) -> Option<f64> {
    let total: f64 = values.iter().map(|v| v.1).sum();
    if values.is_empty() || total <= 0.0 {
        return None;
    }
    values.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut acc = 0.0;
    for &(value, weight) in values.iter() {
        acc += weight;
        if acc >= total / 2.0 {
            return Some(value);
        }
    }
    values.last().map(|v| v.0)
}

fn ratio(count: usize, total: usize) -> Option<f64> {
    (total > 0).then_some(count as f64 / total as f64)
}

type P = (f64, f64);

/// Resampling step of [`tremor`], in x-heights.
pub const TREMOR_STEP: f64 = 0.02;
/// Gaussian smoothing of [`tremor`], in x-heights of arc length.
pub const TREMOR_SIGMA: f64 = 0.08;
/// Shortest stroke [`tremor`] measures, in x-heights of arc length.
pub const TREMOR_MIN_LENGTH: f64 = 1.0;

/// Micro-tremor of one stroke given in x-heights: its length over the
/// length of the same stroke smoothed with a Gaussian of [`TREMOR_SIGMA`]
/// of arc length, minus one, after resampling every [`TREMOR_STEP`]. A
/// smooth stroke gives about 0; wobbles of a few hundredths of an x-height
/// along it raise it. `None` below [`TREMOR_MIN_LENGTH`].
pub fn tremor(stroke: &[P]) -> Option<f64> {
    let segment = |a: P, b: P| (b.0 - a.0).hypot(b.1 - a.1);
    let total: f64 = stroke.windows(2).map(|w| segment(w[0], w[1])).sum();
    if !total.is_finite() || total < TREMOR_MIN_LENGTH {
        return None;
    }
    // Resample by arc length.
    let n = (total / TREMOR_STEP).round() as usize + 1;
    let mut points = Vec::with_capacity(n);
    let (mut j, mut walked) = (0, 0.0);
    for i in 0..n {
        let target = total * i as f64 / (n - 1) as f64;
        while j + 2 < stroke.len() && walked + segment(stroke[j], stroke[j + 1]) < target {
            walked += segment(stroke[j], stroke[j + 1]);
            j += 1;
        }
        let l = segment(stroke[j], stroke[j + 1]);
        let f = if l > 0.0 {
            ((target - walked) / l).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (a, b) = (stroke[j], stroke[j + 1]);
        points.push((a.0 + f * (b.0 - a.0), a.1 + f * (b.1 - a.1)));
    }
    let sigma = TREMOR_SIGMA / TREMOR_STEP;
    let reach = (3.0 * sigma).ceil() as isize;
    let smooth: Vec<P> = (0..n as isize)
        .map(|i| {
            let (mut x, mut y, mut w) = (0.0, 0.0, 0.0);
            for d in -reach..=reach {
                let k = (i + d).clamp(0, n as isize - 1) as usize;
                let g = (-0.5 * (d as f64 / sigma).powi(2)).exp();
                x += g * points[k].0;
                y += g * points[k].1;
                w += g;
            }
            (x / w, y / w)
        })
        .collect();
    let length = |p: &[P]| p.windows(2).map(|w| segment(w[0], w[1])).sum::<f64>();
    let smoothed = length(&smooth);
    (smoothed > 0.0).then(|| length(&points) / smoothed - 1.0)
}

/// Measure one aligned line. Nothing in the input is modified.
/// Least-squares parabola `y = a x² + b x + c` through the points, as
/// `[a, b, c]`; None when the points do not fix it.
fn quadratic(points: &[P]) -> Option<[f64; 3]> {
    // Normal equations: sums of x^k and of x^k y.
    let mut s = [0.0f64; 5];
    let mut t = [0.0f64; 3];
    for &(x, y) in points {
        let mut xk = 1.0;
        for k in 0..5 {
            s[k] += xk;
            if k < 3 {
                t[k] += xk * y;
            }
            xk *= x;
        }
    }
    let m = [[s[4], s[3], s[2]], [s[3], s[2], s[1]], [s[2], s[1], s[0]]];
    let det = |m: &[[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det(&m);
    if d.abs() < 1e-12 {
        return None;
    }
    let rhs = [t[2], t[1], t[0]];
    let mut out = [0.0; 3];
    for (k, o) in out.iter_mut().enumerate() {
        let mut mk = m;
        for r in 0..3 {
            mk[r][k] = rhs[r];
        }
        *o = det(&mk) / d;
    }
    Some(out)
}

pub fn measure_line(line: &AlignedLine<'_>) -> Result<LineStyle, StyleError> {
    let chars: Vec<char> = line.text.chars().collect();
    if line.letters.len() != line.ink.strokes.len()
        || line
            .ink
            .strokes
            .iter()
            .zip(line.letters)
            .any(|(s, l)| s.points.len() != l.len())
    {
        return Err(StyleError::AlignmentShape);
    }
    if line
        .letters
        .iter()
        .flatten()
        .any(|&i| i as usize >= chars.len())
    {
        return Err(StyleError::IndexOutOfText);
    }
    let mut strokes: Vec<Vec<(P, Option<f64>, u32)>> = line
        .ink
        .strokes
        .iter()
        .zip(line.letters)
        .map(|(s, l)| {
            s.points
                .iter()
                .zip(l)
                .map(|(p, &i)| ((f64::from(p.x), f64::from(p.y)), p.t.map(f64::from), i))
                .collect()
        })
        .collect();
    if strokes
        .iter()
        .flatten()
        .any(|(p, t, _)| !p.0.is_finite() || !p.1.is_finite() || t.is_some_and(|t| !t.is_finite()))
    {
        return Err(StyleError::NonFinite);
    }
    let mut out = LineStyle::default();

    // Vertical extent and bottom of every character, over all its points.
    let n = chars.len();
    let mut top = vec![f64::INFINITY; n];
    let mut bottom = vec![f64::NEG_INFINITY; n];
    let mut centre_x = vec![0.0; n];
    let mut count = vec![0usize; n];
    for &((x, y), _, i) in strokes.iter().flatten() {
        let i = i as usize;
        top[i] = top[i].min(y);
        bottom[i] = bottom[i].max(y);
        centre_x[i] += x;
        count[i] += 1;
    }
    let extent = |set: &str| -> Vec<f64> {
        (0..n)
            .filter(|&i| count[i] > 0 && set.contains(chars[i]))
            .map(|i| bottom[i] - top[i])
            .collect()
    };
    let mut body = extent(BODY);
    let mut level = extent(X_HEIGHT_LETTERS);
    if level.is_empty() {
        level.clone_from(&body);
    }
    let Some(xh) = median(&mut level).filter(|h| *h > 0.0) else {
        return Ok(out);
    };
    out.x_height = Some(xh);
    let mut deviations: Vec<f64> = level.iter().map(|h| (h - xh).abs()).collect();
    out.height_cv = median(&mut deviations).map(|mad| mad / xh);
    out.ascender_ratio = median(&mut extent(ASCENDERS)).map(|h| h / xh);
    out.descender_ratio = median(&mut extent(DESCENDERS)).map(|h| h / xh - 1.0);
    body.clear();
    let mut angle = 0.0_f64;

    // Baseline: least squares line through the bottoms of body letters.
    let bases: Vec<P> = (0..n)
        .filter(|&i| count[i] > 0 && BODY.contains(chars[i]))
        .map(|i| (centre_x[i] / count[i] as f64, bottom[i]))
        .collect();
    if bases.len() >= 3 {
        let m = bases.len() as f64;
        let (mx, my) = (
            bases.iter().map(|p| p.0).sum::<f64>() / m,
            bases.iter().map(|p| p.1).sum::<f64>() / m,
        );
        let sxx: f64 = bases.iter().map(|p| (p.0 - mx).powi(2)).sum();
        let sxy: f64 = bases.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
        let slope = if sxx > 0.0 { sxy / sxx } else { 0.0 };
        let ss: f64 = bases
            .iter()
            .map(|p| (p.1 - my - slope * (p.0 - mx)).powi(2))
            .sum();
        out.baseline_sd = Some((ss / (m - 2.0)).sqrt() / xh);
        angle = slope.atan();
        out.baseline_angle = Some(angle.to_degrees());
        // The bowed baseline, in x-heights about the centroid, from 4 bases.
        let mut curve: Option<[f64; 3]> = None;
        if bases.len() >= 4 {
            let u: Vec<P> = bases
                .iter()
                .map(|p| ((p.0 - mx) / xh, (p.1 - my) / xh))
                .collect();
            curve = quadratic(&u);
            if let Some([a, _, _]) = curve {
                // Over the whole line, ink from end to end, not only the
                // span of the body letters.
                let (lo, hi) = strokes
                    .iter()
                    .flatten()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |r, p| {
                        (r.0.min(p.0 .0), r.1.max(p.0 .0))
                    });
                let (lo, hi) = (lo / xh, hi / xh);
                // y is down: a positive a lowers both ends below the middle.
                out.baseline_bow = Some(a * ((hi - lo) / 2.0).powi(2));
            }
        }
        // Each word's baseline: the median bottom of its body letters.
        let mut offsets: Vec<f64> = Vec::new();
        let mut word: Vec<(f64, f64)> = Vec::new();
        let flush = |word: &mut Vec<(f64, f64)>, offsets: &mut Vec<f64>| {
            if !word.is_empty() {
                let mut bottoms: Vec<f64> = word.iter().map(|p| p.1).collect();
                let x = word.iter().map(|p| p.0).sum::<f64>() / word.len() as f64;
                if let Some(b) = median(&mut bottoms) {
                    // Around the bowed baseline when there is one, so that
                    // a bow is not counted as word offsets.
                    let u = (x - mx) / xh;
                    let line = match curve {
                        Some([a, b1, c]) => a * u * u + b1 * u + c,
                        None => slope * (x - mx) / xh,
                    };
                    offsets.push((b - my) / xh - line);
                }
                word.clear();
            }
        };
        for i in 0..n {
            if chars[i].is_whitespace() {
                flush(&mut word, &mut offsets);
            } else if count[i] > 0 && BODY.contains(chars[i]) {
                word.push((centre_x[i] / count[i] as f64, bottom[i]));
            }
        }
        flush(&mut word, &mut offsets);
        if offsets.len() >= 3 {
            let mean = offsets.iter().sum::<f64>() / offsets.len() as f64;
            let var = offsets.iter().map(|o| (o - mean).powi(2)).sum::<f64>()
                / (offsets.len() - 1) as f64;
            out.word_offset_sd = Some(var.sqrt());
        }
    }
    // Height along the line: body letters that end at the x-height.
    let sized: Vec<P> = (0..n)
        .filter(|&i| count[i] > 0 && X_HEIGHT_LETTERS.contains(chars[i]))
        .map(|i| {
            (
                centre_x[i] / count[i] as f64 / xh,
                (bottom[i] - top[i]) / xh,
            )
        })
        .collect();
    if sized.len() >= 4 {
        let m = sized.len() as f64;
        let (mx, my) = (
            sized.iter().map(|p| p.0).sum::<f64>() / m,
            sized.iter().map(|p| p.1).sum::<f64>() / m,
        );
        let sxx: f64 = sized.iter().map(|p| (p.0 - mx).powi(2)).sum();
        let sxy: f64 = sized.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
        if sxx > 0.0 {
            out.size_slope = Some(sxy / sxx);
        }
    }
    // Work in the line's frame from here on: rotate the baseline to horizontal.
    let (sin, cos) = angle.sin_cos();
    for p in strokes.iter_mut().flatten() {
        let (x, y) = p.0;
        p.0 = (x * cos + y * sin, -x * sin + y * cos);
    }

    // Slant from descending, near-vertical segments.
    let mut shears = Vec::new();
    for stroke in &strokes {
        for pair in stroke.windows(2) {
            let (dx, dy) = (pair[1].0 .0 - pair[0].0 .0, pair[1].0 .1 - pair[0].0 .1);
            if dy > 0.0 && dx.abs() < dy {
                shears.push((-dx / dy, dx.hypot(dy)));
            }
        }
    }
    out.slant = weighted_median(&mut shears);
    let shear = out.slant.unwrap_or(0.0);

    // Words as runs of non-space characters.
    let mut words: Vec<std::ops::Range<usize>> = Vec::new();
    let mut start = None;
    for (i, c) in chars.iter().enumerate() {
        match (c.is_whitespace(), start) {
            (false, None) => start = Some(i),
            (true, Some(s)) => {
                words.push(s..i);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        words.push(s..n);
    }
    let word_of = |i: u32| words.iter().position(|w| w.contains(&(i as usize)));

    // De-slanted horizontal extent of each word.
    let mut boxes = vec![(f64::INFINITY, f64::NEG_INFINITY); words.len()];
    for &((x, y), _, i) in strokes.iter().flatten() {
        if let Some(w) = word_of(i) {
            let x = x + shear * y;
            boxes[w].0 = boxes[w].0.min(x);
            boxes[w].1 = boxes[w].1.max(x);
        }
    }
    let mut widths: Vec<f64> = words
        .iter()
        .zip(&boxes)
        .filter(|(_, b)| b.1 > b.0)
        .map(|(w, b)| (b.1 - b.0) / w.len() as f64 / xh)
        .collect();
    out.letter_width = median(&mut widths);
    let mut gaps: Vec<f64> = boxes
        .windows(2)
        .filter(|b| b[0].1 > b[0].0 && b[1].1 > b[1].0)
        .map(|b| (b[1].0 - b[0].1) / xh)
        .collect();
    out.word_gap = median(&mut gaps);

    // Joins: a boundary k → k+1 is connected when one stroke goes from k to k+1.
    let mut joined = vec![false; n];
    let mut starts_stroke = vec![false; n];
    for stroke in &strokes {
        if let Some(first) = stroke.first() {
            starts_stroke[first.2 as usize] = true;
        }
        for pair in stroke.windows(2) {
            if pair[1].2 == pair[0].2 + 1 {
                joined[pair[1].2 as usize] = true;
            }
        }
    }
    let (mut boundaries, mut connected, mut rounds, mut lifted) = (0, 0, 0, 0);
    for w in &words {
        for k in w.start + 1..w.end {
            boundaries += 1;
            connected += usize::from(joined[k]);
            if ROUNDS.contains(chars[k]) {
                rounds += 1;
                lifted += usize::from(!joined[k] && starts_stroke[k]);
            }
        }
    }
    out.connection_rate = ratio(connected, boundaries);
    out.lift_before_round = ratio(lifted, rounds);

    let length = |s: &[(P, Option<f64>, u32)]| -> f64 {
        s.windows(2)
            .map(|p| (p[1].0 .0 - p[0].0 .0).hypot(p[1].0 .1 - p[0].0 .1))
            .sum()
    };
    let long = strokes
        .iter()
        .filter(|s| length(s) > 0.5 * xh && s.first().is_some_and(|p| word_of(p.2).is_some()))
        .count();
    out.strokes_per_word = (!words.is_empty()).then_some(long as f64 / words.len() as f64);

    // Looped ascenders.
    let (mut ascenders, mut looped) = (0, 0);
    for i in (0..n).filter(|&i| count[i] > 0 && ASCENDERS.contains(chars[i])) {
        ascenders += 1;
        // Above 1.4 x-heights over the letter's bottom, a loop is open
        // horizontally; a retraced stem is not. Coordinates are de-slanted.
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for &((x, y), _, j) in strokes.iter().flatten() {
            if j as usize == i && bottom[i] - y > 1.4 * xh {
                lo = lo.min(x + shear * y);
                hi = hi.max(x + shear * y);
            }
        }
        looped += usize::from(hi - lo > 0.15 * xh);
    }
    out.looped_ascenders = ratio(looped, ascenders);

    // Micro-tremor of the longer strokes.
    let mut tremors: Vec<f64> = strokes
        .iter()
        .filter_map(|s| {
            let path: Vec<P> = s.iter().map(|p| (p.0 .0 / xh, p.0 .1 / xh)).collect();
            tremor(&path)
        })
        .collect();
    out.tremor = median(&mut tremors);

    // Kinematics, only when every point has a time.
    if strokes.iter().flatten().all(|p| p.1.is_some()) {
        let (mut path, mut time) = (0.0, 0.0);
        let mut pauses = Vec::new();
        let mut previous_end: Option<f64> = None;
        for s in strokes.iter().filter(|s| !s.is_empty()) {
            let (t0, t1) = (s[0].1.unwrap(), s[s.len() - 1].1.unwrap());
            path += length(s);
            time += t1 - t0;
            if let Some(end) = previous_end {
                pauses.push(t0 - end);
            }
            previous_end = Some(t1);
        }
        out.speed = (time > 0.0).then_some(path / xh / (time / 1000.0));
        out.pause_ms = median(&mut pauses);
    }
    Ok(out)
}
