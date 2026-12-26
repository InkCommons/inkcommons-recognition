//! Systems of equations: a tall left brace in one stroke and two to six
//! complete equations to its right, read row by row (ADR 0052).
//!
//! This is the reference behaviour of the site's Formula preview (formerly
//! `recognition/demo/system-rows.mjs` in inkcommons.github.io, PR #168):
//!
//! - the brace is found by its shape and position only, so it can be drawn
//!   first, between the rows or last; a sharp central cusp, a slightly
//!   S-shaped brace (a sharp tip, both ends on the right, a hook then a
//!   shoulder) or a rounded brace with curled ends;
//! - three to six rows are separated by white space between the central
//!   halves of the strokes, so a descender may reach into the next row, at
//!   the most compact of a few page slopes that all agree on the rows; a
//!   fraction's numerator and denominator join the row of its bar, and a
//!   row with a fraction may be taller than the others;
//! - two rows come from the page reader, or else from a geometric split in
//!   the empty band of stroke centres around the brace's middle;
//! - every row must read as one complete equation `a = b` with no
//!   unassigned ink, or there is no system.
//!
//! The original points and their pen order are never changed. Each row is
//! read in pen order, and its candidate's stroke indices are local to the
//! row's own stroke list.
use super::{recognize_math_page_rescored, recognize_math_region_rescored, MathPage, PageOptions};
use crate::math::{MathCandidate, MathRecognition, MathRegion};
use crate::math_parse::Rescoring;
use crate::symbol_mlp::StrokeModel;
use crate::{Error, Ink, InkRange, Model, Point, Stroke};
use std::cell::RefCell;
use std::collections::BTreeSet;

/// Candidates requested for each row and for the page, as in the site.
const ROW_CANDIDATES: usize = 5;

/// What the system reader needs from a maths recogniser. Implemented for
/// the stroke model by [`ModelReader`]; tests use synthetic readers.
pub trait SystemReader {
    /// Read every stroke of `ink`, in order, as one maths region.
    fn recognize(&self, ink: &Ink, n: usize) -> Result<MathRecognition, Error>;
    /// Analyse `ink` as a page and read each maths region found.
    fn recognize_page(&self, ink: &Ink, n: usize) -> Result<MathPage, Error>;
}

/// The stroke model with its identity and optional LaTeX prior: the reader
/// of `inkrec math-read`, the C interface and the WebAssembly maths module.
pub struct ModelReader<'a> {
    pub model: &'a StrokeModel,
    pub id: &'a Model,
    pub rescoring: Option<&'a Rescoring<'a>>,
}

impl SystemReader for ModelReader<'_> {
    fn recognize(&self, ink: &Ink, n: usize) -> Result<MathRecognition, Error> {
        let strokes: Vec<u32> = (0..ink.strokes.len() as u32).collect();
        recognize_math_region_rescored(self.model, ink, &strokes, self.id, n, self.rescoring)
    }

    fn recognize_page(&self, ink: &Ink, n: usize) -> Result<MathPage, Error> {
        recognize_math_page_rescored(
            self.model,
            ink,
            PageOptions::default(),
            self.id,
            n,
            self.rescoring,
        )
    }
}

/// One equation of a system: a maths region, as in the `inkcommons-math`
/// annotation, and its reading.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct SystemRow {
    /// Input stroke indices of the row, in the order the row was read.
    pub strokes: Vec<u32>,
    /// A final maths result v1 with exactly one candidate, the equation.
    /// Its stroke indices are local to `strokes`.
    pub result: MathRecognition,
}

impl SystemRow {
    /// The row's equation.
    pub fn candidate(&self) -> &MathCandidate {
        &self.result.candidates[0]
    }
}

/// A system of equations found in the input ink.
#[derive(Clone, Debug, PartialEq)]
pub struct MathSystem {
    /// Input stroke index of the brace.
    pub brace: u32,
    /// Top to bottom, two to six rows.
    pub rows: Vec<SystemRow>,
}

impl MathSystem {
    /// `\begin{cases} … \\ … \end{cases}`, with each row's canonical LaTeX.
    pub fn latex(&self) -> String {
        let rows: Vec<&str> = self
            .rows
            .iter()
            .map(|r| r.candidate().latex.as_str())
            .collect();
        format!("\\begin{{cases}} {} \\end{{cases}}", rows.join(" \\\\ "))
    }

    /// One MathML Core `math` element: a stretchy brace and a table with
    /// one row per equation. `data-row` gives the row index, and the
    /// `data-symbol` attributes inside a row index that row's symbols.
    pub fn mathml(&self) -> String {
        const OPEN: &str = "<math xmlns=\"http://www.w3.org/1998/Math/MathML\">";
        let mut table = String::new();
        for (i, row) in self.rows.iter().enumerate() {
            let inner = row
                .candidate()
                .mathml
                .strip_prefix(OPEN)
                .and_then(|m| m.strip_suffix("</math>"))
                .unwrap_or(&row.candidate().mathml);
            table.push_str(&format!(
                "<mtr data-row=\"{i}\"><mtd><mrow>{inner}</mrow></mtd></mtr>"
            ));
        }
        format!("{OPEN}<mrow><mo stretchy=\"true\">{{</mo><mtable>{table}</mtable></mrow></math>")
    }
}

/// Read `ink` as a system of equations with the stroke model, or `None`
/// for an ordinary formula. Errors of the underlying reads count as no
/// system, as in the site, so the caller falls back to one region.
pub fn recognize_math_system(
    model: &StrokeModel,
    ink: &Ink,
    id: &Model,
    rescoring: Option<&Rescoring>,
) -> Option<MathSystem> {
    read_system(
        &ModelReader {
            model,
            id,
            rescoring,
        },
        ink,
    )
    .ok()
    .flatten()
}

#[derive(Clone, Copy, Debug)]
struct Bounds {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

type Path = Vec<(f64, f64)>;

fn path(stroke: &Stroke) -> Path {
    stroke
        .points
        .iter()
        .map(|p| (p.x as f64, p.y as f64))
        .collect()
}

fn bounds_of(path: &[(f64, f64)], slope: f64) -> Bounds {
    let mut b = Bounds {
        left: f64::INFINITY,
        right: f64::NEG_INFINITY,
        top: f64::INFINITY,
        bottom: f64::NEG_INFINITY,
    };
    for &(x, y) in path {
        b.left = b.left.min(x);
        b.right = b.right.max(x);
        let projected = y - slope * x;
        b.top = b.top.min(projected);
        b.bottom = b.bottom.max(projected);
    }
    b
}

fn stroke_bounds(ink: &Ink, slope: f64) -> Vec<Bounds> {
    ink.strokes
        .iter()
        .map(|s| bounds_of(&path(s), slope))
        .collect()
}

fn min(values: impl Iterator<Item = f64>) -> f64 {
    values.fold(f64::INFINITY, f64::min)
}

fn max(values: impl Iterator<Item = f64>) -> f64 {
    values.fold(f64::NEG_INFINITY, f64::max)
}

struct Frame {
    index: usize,
    bounds: Vec<Bounds>,
    pair_only: bool,
}

// Only try a page reading for a tall leading stroke with a central cusp.
// Allow up to six rows of 30 strokes and the brace itself.
fn possible_brace(ink: &Ink) -> Option<Frame> {
    let n = ink.strokes.len();
    if !(9..=181).contains(&n) {
        return None;
    }
    let bounds = stroke_bounds(ink, 0.);
    let index = (0..n).find(|&i| {
        bounds
            .iter()
            .enumerate()
            .all(|(j, b)| j == i || b.left > bounds[i].right)
    })?;
    let path = path(&ink.strokes[index]);
    if path.len() < 7 {
        return None;
    }
    let Bounds {
        left,
        right,
        top,
        bottom,
    } = bounds[index];
    let (w, h) = (right - left, bottom - top);
    if h <= 0. || w < h * 0.06 || w > h * 0.28 {
        return None;
    }
    let frame = |pair_only| {
        Some(Frame {
            index,
            bounds: bounds.clone(),
            pair_only,
        })
    };
    if has_cusp(&path, left, top, w, h) || has_sharp_tip(&path, left, top, w, h) {
        return frame(false);
    }
    if n <= 61 && (has_curled_ends(&path, left, top, w, h) || has_leaning_curls(&path, top, h)) {
        return frame(true);
    }
    None
}

// A leaning stem can hide the lower curl. Measure turns relative to
// the chord between the ends, keeping original ink for recognition.
fn has_leaning_curls(path: &[(f64, f64)], top: f64, height: f64) -> bool {
    let (first, last) = (path[0], path[path.len() - 1]);
    if (last.1 - first.1).abs() < 0.85 * height {
        return false;
    }
    let slope = (last.0 - first.0) / (last.1 - first.1);
    if slope.abs() < 0.06 || slope.abs() > 0.2 {
        return false;
    }
    let upright: Path = path
        .iter()
        .map(|&(x, y)| (x - slope * (y - top), y))
        .collect();
    let b = bounds_of(&upright, 0.);
    let width = b.right - b.left;
    width >= 0.06 * height
        && width <= 0.28 * height
        && has_curled_ends(&upright, b.left, top, width, height)
}

fn has_cusp(path: &[(f64, f64)], left: f64, top: f64, w: f64, h: f64) -> bool {
    let (first, last) = (path[0], path[path.len() - 1]);
    // One end can stop at the shoulder. Keep a full hook at the other end.
    if first.0.max(last.0) < left + 0.68 * w
        || first.0.min(last.0) < left + 0.4 * w
        || (first.1 - last.1).abs() < 0.85 * h
    {
        return false;
    }
    let (mut upper, mut tip, mut lower) = (false, false, false);
    for &(px, py) in path {
        let (x, y) = ((px - left) / w, (py - top) / h);
        if !(0.4..=0.6).contains(&y) && x < 0.18 {
            return false;
        }
        if (0.43..=0.57).contains(&y) && x <= 0.1 {
            tip = true;
        }
        // Require shoulders close to the cusp. A round parenthesis can also
        // have inset points near its ends, especially with sparse sampling.
        if (0.25..=0.78).contains(&x) {
            if (0.30..0.43).contains(&y) {
                upper = true;
            }
            if (0.57..=0.70).contains(&y) {
                lower = true;
            }
        }
    }
    upper && tip && lower && bulges(path, left, top, w, h)
}

// An angle bracket has straight arms. Each arm of a brace bends: some
// point lies at least a tenth of the width off the chord from the arm's
// end to the cusp. A full hook bows left of it; an arm that stops at the
// shoulder bends right of it. (Not in the site's first version.)
fn bulges(path: &[(f64, f64)], left: f64, top: f64, w: f64, h: f64) -> bool {
    let norm: Path = downwards(path)
        .iter()
        .map(|&(x, y)| ((x - left) / w, (y - top) / h))
        .collect();
    let Some(at) = (0..norm.len())
        .filter(|&i| (0.43..=0.57).contains(&norm[i].1))
        .min_by(|&a, &b| norm[a].0.total_cmp(&norm[b].0))
    else {
        return false;
    };
    let tip = norm[at];
    let bow = |end: (f64, f64), arm: &[(f64, f64)]| {
        let dy = tip.1 - end.1;
        dy.abs() > 1e-9
            && arm.iter().any(|&(x, y)| {
                let f = (y - end.1) / dy;
                (0.0..=1.0).contains(&f) && (end.0 + f * (tip.0 - end.0) - x).abs() >= 0.1
            })
    };
    bow(norm[0], &norm[..at]) && bow(norm[norm.len() - 1], &norm[at + 1..])
}

/// The path from its upper end to its lower end.
fn downwards(path: &[(f64, f64)]) -> Path {
    let mut down = path.to_vec();
    if path[0].1 >= path[path.len() - 1].1 {
        down.reverse();
    }
    down
}

// A slightly S-shaped brace: one arm curls left past its own shoulder,
// the other can swing far right before its end. Neither fits the bands
// of has_cusp. Require a sharp tip in the middle, both ends on the right
// and, on one arm, a hook followed by a shoulder. A parenthesis has no
// sharp tip; an angle bracket has no shoulder.
fn has_sharp_tip(path: &[(f64, f64)], left: f64, top: f64, w: f64, h: f64) -> bool {
    let down = downwards(path);
    if down[down.len() - 1].1 - down[0].1 < 0.85 * h {
        return false;
    }
    let norm: Path = down
        .iter()
        .map(|&(x, y)| ((x - left) / w, (y - top) / h))
        .collect();
    if norm[0].0 < 0.6 || norm[norm.len() - 1].0 < 0.6 {
        return false;
    }
    let mut previous = 0f64;
    let mut at: Option<usize> = None;
    for (i, &(x, y)) in norm.iter().enumerate() {
        if y < previous - 0.05 {
            return false;
        }
        previous = previous.max(y);
        if (0.35..=0.65).contains(&y) && at.is_none_or(|a| x < norm[a].0) {
            at = Some(i);
        }
    }
    let Some(at) = at else { return false };
    let tip = norm[at];
    if tip.0 > 0.1 {
        return false;
    }
    // Outside the middle band, the stroke stays clear of the tip.
    if norm
        .iter()
        .any(|&(x, y)| (y < 0.3 || y > 0.7) && x < tip.0 + 0.1)
    {
        return false;
    }
    // Sharp: both arms are far from the tip within a fifth of the height.
    let near = |arm: &[(f64, f64)]| {
        arm.iter()
            .any(|&(x, y)| (y - tip.1).abs() <= 0.2 && x >= tip.0 + 0.45)
    };
    if !near(&norm[..at]) || !near(&norm[at + 1..]) {
        return false;
    }
    // From an end toward the tip: a deep hook, then a shoulder at least a
    // quarter of the width farther right, before the tip.
    let curl = |arm: &mut dyn Iterator<Item = &(f64, f64)>| {
        let mut hook = f64::INFINITY;
        for &(x, _) in arm {
            if x - hook >= 0.25 && hook <= 0.5 {
                return true;
            }
            hook = hook.min(x);
        }
        false
    };
    curl(&mut norm[..at].iter()) || curl(&mut norm[at + 1..].iter().rev())
}

// A rounded brace can reach farther left at its hooks than at its cusp.
// In pen order from top to bottom, require two left curls, two right
// shoulders and an indentation between them. A parenthesis has no shoulders.
fn has_curled_ends(path: &[(f64, f64)], left: f64, top: f64, w: f64, h: f64) -> bool {
    let down = downwards(path);
    if down[down.len() - 1].1 - down[0].1 < 0.85 * h {
        return false;
    }
    // Locate the indentation first. A shoulder can extend into the middle
    // band when one curl is much narrower than the other.
    let mut previous = 0f64;
    let mut tip = f64::INFINITY;
    let mut at: Option<usize> = None;
    for (i, &(px, py)) in down.iter().enumerate() {
        let (x, y) = ((px - left) / w, (py - top) / h);
        if y < previous - 0.05 {
            return false;
        }
        previous = previous.max(y);
        if (0.42..=0.60).contains(&y) && x < tip {
            at = Some(i);
            tip = x;
        }
    }
    let Some(at) = at else { return false };
    let curl = |start: usize, upper: bool| -> Option<f64> {
        let (mut hook, mut shoulder) = (f64::INFINITY, f64::NEG_INFINITY);
        let indices: Vec<usize> = if upper {
            (start..at).collect()
        } else {
            (at + 1..=start).rev().collect()
        };
        for i in indices {
            let x = (down[i].0 - left) / w;
            let y = (down[i].1 - top) / h;
            if if upper { y < 0.28 } else { y > 0.80 } {
                hook = hook.min(x);
            } else {
                shoulder = shoulder.max(x);
            }
        }
        let end = (down[start].0 - left) / w;
        // Measure each turn against its own curl, with a noise floor.
        let span = 0.5f64.max(end.max(shoulder) - hook.min(tip));
        if shoulder - hook < 0.2 * span || shoulder - tip < 0.3 * span {
            return None;
        }
        Some((end - hook) / span)
    };
    let (Some(upper), Some(lower)) = (curl(0, true), curl(down.len() - 1, false)) else {
        return false;
    };
    // With a full upper hook, the lower curl can end vertically after
    // bending back in. Require a sustained stem to exclude pen-up jitter.
    if upper >= 0.3 && lower < 0.05 {
        let end = down[down.len() - 1];
        for i in (at + 1..down.len().saturating_sub(1)).rev() {
            if (down[i].0 - end.0).abs() > 0.06 * w {
                break;
            }
            if end.1 - down[i].1 >= 0.06 * h {
                return true;
            }
        }
    }
    // One end can stop just after turning, if the other has a full hook.
    upper.min(lower) >= 0.15 || (upper.min(lower) >= 0.05 && upper.max(lower) >= 0.3)
}

/// The central half of a stroke's height. A descender or an ascender can
/// reach into the next row; its middle stays in its own row.
fn core(b: &Bounds) -> (f64, f64) {
    let trim = 0.25 * (b.bottom - b.top);
    (b.top + trim, b.bottom - trim)
}

/// How [`separate_rows`] separates bands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bands {
    /// White space between whole strokes, rows of about equal height: the
    /// site's first rule, tried first.
    Boxes,
    /// White space between stroke cores, with fractions joined to their
    /// row and rows of different heights: tried only when `Boxes` finds
    /// no system.
    Cores,
}

/// A horizontal bar: a fraction bar, a minus sign or a bar of `=`.
fn flat(b: &Bounds) -> bool {
    b.bottom - b.top <= 0.25 * (b.right - b.left)
}

/// Rows of three to six equations separated by white space, in page order,
/// each with its strokes in pen order. `None`: fewer than three bands, for
/// the two-equation reader. `Some(empty)`: not a system.
///
/// With [`Bands::Cores`], bands are separated on the stroke cores, so a
/// descender that reaches into the next row does not join the two rows. A
/// band under or over a fraction bar, within its width, is that fraction's
/// denominator or numerator and joins the bar's row, as does a small band
/// of bars only. Rows can differ in height, as a row with a fraction is
/// taller.
fn separate_rows(bounds: &[Bounds], brace: usize, mode: Bands) -> Option<Vec<Vec<u32>>> {
    let frame = bounds[brace];
    let height = frame.bottom - frame.top;
    let cores = mode == Bands::Cores;
    let core = |b: &Bounds| if cores { core(b) } else { (b.top, b.bottom) };
    let mut ids: Vec<usize> = (0..bounds.len()).filter(|&i| i != brace).collect();
    ids.sort_by(|&a, &b| core(&bounds[a]).0.total_cmp(&core(&bounds[b]).0));
    struct Band {
        top: f64,
        bottom: f64,
        /// The lowest core bottom but one: on cores, a single stroke that
        /// reaches lower (a long descender) does not join the next row.
        second: f64,
        ids: Vec<u32>,
    }
    let mut bands: Vec<Band> = Vec::new();
    for id in ids {
        let (top, bottom) = core(&bounds[id]);
        match bands.last_mut() {
            Some(last)
                if top
                    - if cores && last.ids.len() >= 3 {
                        last.second
                    } else {
                        last.bottom
                    }
                    <= height * 0.025 =>
            {
                last.ids.push(id as u32);
                last.second = last.second.max(bottom.min(last.bottom));
                last.bottom = last.bottom.max(bottom);
            }
            _ => bands.push(Band {
                top,
                bottom,
                second: f64::NEG_INFINITY,
                ids: vec![id as u32],
            }),
        }
    }
    let extent = |ids: &[u32]| {
        let b = |i: &u32| bounds[*i as usize];
        Bounds {
            left: min(ids.iter().map(|i| b(i).left)),
            right: max(ids.iter().map(|i| b(i).right)),
            top: min(ids.iter().map(|i| b(i).top)),
            bottom: max(ids.iter().map(|i| b(i).bottom)),
        }
    };
    // Does band `part` belong to the adjacent band `row`?
    let belongs = |part: &[u32], row: &[u32], below: bool| {
        let p = extent(part);
        let fraction = row.iter().any(|&s| {
            let bar = bounds[s as usize];
            let (w, slack) = (bar.right - bar.left, 0.15 * (bar.right - bar.left));
            let gap = if below {
                p.top - bar.bottom
            } else {
                bar.top - p.bottom
            };
            flat(&bar)
                && w >= 0.04 * height
                && p.left >= bar.left - slack
                && p.right <= bar.right + slack
                && (-0.02 * height..=0.15 * height).contains(&gap)
        });
        let bars = part.len() < 4 && part.iter().all(|&s| flat(&bounds[s as usize])) && {
            let r = extent(row);
            p.left < r.right && r.left < p.right
        };
        fraction || bars
    };
    'merge: loop {
        for k in (0..bands.len()).filter(|_| cores) {
            // Above first, then below.
            for n in [k.wrapping_sub(1), k + 1] {
                if n >= bands.len() || !belongs(&bands[k].ids, &bands[n].ids, n < k) {
                    continue;
                }
                let part = bands.remove(k);
                let n = if n > k { n - 1 } else { n };
                let row = &mut bands[n];
                row.ids.extend(part.ids);
                row.top = row.top.min(part.top);
                row.bottom = row.bottom.max(part.bottom);
                continue 'merge;
            }
        }
        break;
    }
    if bands.len() < 3 {
        return None; // The two-equation reader.
    }
    // Never turn fragments of a larger system into a pair.
    if bands.len() > 6 {
        return Some(Vec::new());
    }
    let pitch = height / bands.len() as f64;
    let (tallest, off) = if cores { (1.5, 0.6) } else { (1.1, 0.4) };
    for (i, band) in bands.iter().enumerate() {
        let row = extent(&band.ids);
        let middle = frame.top + (i as f64 + 0.5) * pitch;
        let h = row.bottom - row.top;
        if band.ids.len() < 4
            || band.ids.len() > 30
            || h < 0.25 * pitch
            || h > tallest * pitch
            || ((row.top + row.bottom) / 2. - middle).abs() > off * pitch
            || row.left - frame.right > pitch
        {
            return Some(Vec::new());
        }
    }
    Some(
        bands
            .into_iter()
            .map(|mut band| {
                band.ids.sort_unstable();
                band.ids
            })
            .collect(),
    )
}

fn sub_ink(ink: &Ink, ids: &[u32]) -> Ink {
    Ink {
        strokes: ids
            .iter()
            .map(|&i| ink.strokes[i as usize].clone())
            .collect(),
    }
}

fn linear(candidate: &MathCandidate) -> String {
    let labels: Vec<&str> = candidate.symbols.iter().map(|s| s.label.as_str()).collect();
    labels.join(" ")
}

fn is_digit(label: &str) -> bool {
    label.len() == 1 && label.as_bytes()[0].is_ascii_digit()
}

/// `a = b`: one equality with something on each side (`/^[^=]+ = [^=]+$/`).
fn one_equation(latex: &str) -> bool {
    let mut parts = latex.split('=');
    let (Some(left), Some(right), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    left.len() >= 2 && left.ends_with(' ') && right.len() >= 2 && right.starts_with(' ')
}

/// `/ = \d \^ \{ \d \}$/`: a power of a digit right after the equality.
fn number_power(latex: &str) -> bool {
    let b = latex.as_bytes();
    if b.len() < 12 {
        return false;
    }
    let s = &b[b.len() - 12..];
    s[..3] == *b" = "
        && s[3].is_ascii_digit()
        && s[4..9] == *b" ^ { "
        && s[9].is_ascii_digit()
        && s[10..] == *b" }"
}

/// `/\^ .* = .*\}$/`: a script opened before the equality, closed at the end.
fn script_over_equality(latex: &str) -> bool {
    let Some(p) = latex.find("^ ") else {
        return false;
    };
    let Some(q) = latex[p + 2..].find(" = ").map(|q| q + p + 2) else {
        return false;
    };
    latex.ends_with('}') && latex.len() > q + 3
}

// A superscript can swallow the equality, its right side or a final digit.
// Prefer a baseline reading only when it already exists in the list,
// the same ink owns the same symbols, and the bars align with both sides.
fn equation_choice(candidates: &[MathCandidate], line: &Ink) -> Option<MathCandidate> {
    let best = &candidates[0];
    let Some(index) = best.symbols.iter().position(|s| s.label == "=") else {
        return Some(best.clone());
    };
    if index < 1 || !best.latex.contains('^') {
        return Some(best.clone());
    }
    let digits = &best.symbols[index + 1..];
    let power = number_power(&best.latex);
    let fallback = power.then(|| best.clone());
    if !power && !best.latex.contains("= ^") && !script_over_equality(&best.latex) {
        return Some(best.clone());
    }
    if digits.is_empty() || digits.len() > 2 || !digits.iter().all(|s| is_digit(&s.label)) {
        return fallback;
    }
    let limits = |symbol: &crate::math::MathSymbol| {
        let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
        for r in &symbol.ink {
            let points = line
                .strokes
                .get(r.stroke as usize)
                .map(|s| s.points.as_slice())
                .unwrap_or(&[]);
            let end = (r.end as usize).min(points.len());
            for p in &points[(r.start as usize).min(end)..end] {
                top = top.min(p.y as f64);
                bottom = bottom.max(p.y as f64);
            }
        }
        (top, bottom)
    };
    let bars = limits(&best.symbols[index]);
    let middle = (bars.0 + bars.1) / 2.;
    let left = limits(&best.symbols[0]);
    if middle < left.0 || middle > left.1 {
        return fallback;
    }
    let boxes: Vec<_> = digits.iter().map(limits).collect();
    if boxes.iter().any(|b| b.0 > bars.0 || b.1 < bars.1) {
        return fallback;
    }
    if let [a, b] = boxes[..] {
        // Preserve actual powers. Both digits must share a baseline and size.
        let tolerance = 0.2 * (a.1 - a.0);
        if (b.1 - a.1).abs() > tolerance || (b.0 - a.0).abs() > tolerance {
            return fallback;
        }
    }
    let linear = linear(best);
    if best.latex.split(" = ").next().unwrap_or("").contains('^') && power {
        return Some(best.clone());
    }
    let squeezed: String = best
        .latex
        .chars()
        .filter(|c| !matches!(c, '{' | '}' | '^' | ' '))
        .collect();
    if squeezed != linear.replace(' ', "") {
        return fallback;
    }
    candidates
        .iter()
        .find(|c| {
            c.latex == linear
                && c.symbols.len() == best.symbols.len()
                && c.symbols
                    .iter()
                    .zip(&best.symbols)
                    .all(|(a, b)| a.label == b.label && a.ink == b.ink)
        })
        .cloned()
        .or(fallback)
}

type Rows = Vec<(Vec<u32>, MathCandidate)>;

// Keeps the contract version, vocabulary and model of the reader's last
// result, for the rows of the system.
struct Recorder<'a> {
    inner: &'a dyn SystemReader,
    seen: RefCell<Option<(u32, String, Model)>>,
}

impl Recorder<'_> {
    fn note(&self, r: &MathRecognition) {
        *self.seen.borrow_mut() = Some((r.version, r.vocabulary.clone(), r.model.clone()));
    }
}

impl SystemReader for Recorder<'_> {
    fn recognize(&self, ink: &Ink, n: usize) -> Result<MathRecognition, Error> {
        let result = self.inner.recognize(ink, n)?;
        self.note(&result);
        Ok(result)
    }

    fn recognize_page(&self, ink: &Ink, n: usize) -> Result<MathPage, Error> {
        let page = self.inner.recognize_page(ink, n)?;
        if let Some(r) = page.math.iter().find_map(|m| m.result.as_ref()) {
            self.note(r);
        }
        Ok(page)
    }
}

fn read_rows(
    reader: &dyn SystemReader,
    ink: &Ink,
    rows: &[Vec<u32>],
) -> Result<Option<Rows>, Error> {
    let mut equations = Vec::with_capacity(rows.len());
    for ids in rows {
        let line = sub_ink(ink, ids);
        let result = reader.recognize(&line, ROW_CANDIDATES)?;
        if result.partial || result.candidates.is_empty() {
            return Ok(None);
        }
        match equation_choice(&result.candidates, &line) {
            Some(choice) if choice.unassigned.is_empty() && one_equation(&choice.latex) => {
                equations.push((ids.clone(), choice))
            }
            _ => return Ok(None),
        }
    }
    Ok(Some(equations))
}

// Accept a slope only if all plausible projections agree on exactly
// which strokes form each row. Prefer the most compact such projection.
fn projected_rows(ink: &Ink, frame: &Frame, mode: Bands) -> Option<(f64, Vec<Vec<u32>>)> {
    let mut best: Option<(f64, f64, Vec<Vec<u32>>)> = None;
    for slope in [-0.16, -0.12, -0.08, -0.04, 0., 0.04, 0.08, 0.12, 0.16] {
        let projected;
        let boxes = if slope == 0. {
            &frame.bounds
        } else {
            projected = stroke_bounds(ink, slope);
            &projected
        };
        let Some(rows) = separate_rows(boxes, frame.index, mode).filter(|r| !r.is_empty()) else {
            continue;
        };
        if best.as_ref().is_some_and(|b| b.2 != rows) {
            return None;
        }
        let height: f64 = rows
            .iter()
            .map(|ids| {
                max(ids.iter().map(|&i| boxes[i as usize].bottom))
                    - min(ids.iter().map(|&i| boxes[i as usize].top))
            })
            .sum();
        if best.as_ref().is_none_or(|b| height < b.1) {
            best = Some((slope, height, rows));
        }
    }
    best.map(|(slope, _, rows)| (slope, rows))
}

// Some writers join the two arcs of a cursive x without a pen lift.
// Look for a lower-left turn and a diagonal rising to an upper-right
// turn, with the two arcs bending in opposite directions.
fn joined_turn(path: &[(f64, f64)]) -> Option<usize> {
    if path.len() < 9 {
        return None;
    }
    let b = bounds_of(path, 0.);
    let (w, h) = (b.right - b.left, b.bottom - b.top);
    if h == 0. || h.is_nan() || w < h * 0.5 || w > h * 2. {
        return None;
    }
    let a = path.iter().position(|p| p.1 == b.bottom)?;
    let c = path
        .iter()
        .enumerate()
        .position(|(i, p)| i > a && p.1 <= b.top + 0.1 * h)?;
    if a < 3
        || c < a + 2
        || c + 4 > path.len()
        || path[a].0 > b.left + w * 0.3
        || path[c].0 < b.left + w * 0.7
        || path[0].1 > b.top + 0.4 * h
        || path[path.len() - 1].1 < b.top + 0.6 * h
    {
        return None;
    }
    if !path[1..a].iter().any(|p| p.0 > path[a].0 + 0.35 * w)
        || !path[c + 1..].iter().any(|p| p.0 < path[c].0 - 0.15 * w)
    {
        return None;
    }
    Some(a + 1)
}

// A split is a temporary input to the model. Accept only linear readings
// that keep every symbol on exactly its original ink, including both arcs.
fn matches_ink(
    candidate: &MathCandidate,
    original: &MathCandidate,
    stroke: u32,
    cut: u32,
    length: u32,
) -> bool {
    if !candidate.unassigned.is_empty()
        || candidate.symbols.len() != original.symbols.len()
        || candidate.latex != linear(candidate)
    {
        return false;
    }
    original
        .symbols
        .iter()
        .zip(&candidate.symbols)
        .all(|(o, c)| {
            let expected: Vec<InkRange> = o
                .ink
                .iter()
                .flat_map(|r| {
                    if r.stroke == stroke {
                        vec![
                            InkRange {
                                stroke,
                                start: 0,
                                end: cut,
                            },
                            InkRange {
                                stroke: stroke + 1,
                                start: 0,
                                end: length - cut,
                            },
                        ]
                    } else {
                        vec![InkRange {
                            stroke: r.stroke + u32::from(r.stroke > stroke),
                            ..*r
                        }]
                    }
                })
                .collect();
            c.ink == expected
        })
}

// Bound the retry to one ambiguous symbol in a recovered pair. Keep the
// decoder's own LaTeX and MathML together, never substitute text in place.
// Returns `None` when the original reading stays.
fn review_joined_variable(
    reader: &dyn SystemReader,
    line: &Ink,
    original: &MathCandidate,
    sibling: &MathCandidate,
) -> Result<Option<MathCandidate>, Error> {
    let known = |label: &str| {
        sibling
            .symbols
            .iter()
            .any(|s| s.label == label && s.score >= 0.8)
    };
    let symbols = &original.symbols;
    if !known("x") || original.latex != linear(original) {
        return Ok(None);
    }
    let Some(index) = symbols
        .iter()
        .position(|s| s.label == "v" && s.score < 0.6 && s.ink.len() == 1)
    else {
        return Ok(None);
    };
    let InkRange { stroke, start, end } = symbols[index].ink[0];
    let Some(whole) = line.strokes.get(stroke as usize) else {
        return Ok(None);
    };
    if start != 0 || end as usize != whole.points.len() {
        return Ok(None);
    }
    let Some(cut) = joined_turn(&path(whole)) else {
        return Ok(None);
    };
    let mut split = line.clone();
    let (head, tail) = whole.points.split_at(cut);
    split.strokes.splice(
        stroke as usize..=stroke as usize,
        [
            Stroke {
                points: head.to_vec(),
            },
            Stroke {
                points: tail.to_vec(),
            },
        ],
    );
    let result = reader.recognize(&split, ROW_CANDIDATES)?;
    if result.partial || result.candidates.is_empty() {
        return Ok(None);
    }
    let (cut, length) = (cut as u32, end);
    let agrees = |c: &MathCandidate| {
        matches_ink(c, original, stroke, cut, length) && c.symbols[index].label == "x"
    };
    let first = &result.candidates[0];
    if !agrees(first)
        || symbols
            .iter()
            .enumerate()
            .any(|(i, s)| i != index && first.symbols[i].label != s.label)
    {
        return Ok(None);
    }
    let mut choice = first;
    // Resolve at most one further weak digit/letter ambiguity, only with
    // independent support from the isolated stroke and the other equation.
    for candidate in &result.candidates[1..] {
        if !agrees(candidate) {
            continue;
        }
        let differences: Vec<usize> = (0..candidate.symbols.len())
            .filter(|&i| candidate.symbols[i].label != first.symbols[i].label)
            .collect();
        let [d] = differences[..] else { continue };
        let (alt, prev) = (&candidate.symbols[d], &symbols[d]);
        let lower = alt.label.len() == 1 && alt.label.as_bytes()[0].is_ascii_lowercase();
        if !is_digit(&prev.label)
            || prev.score >= 0.6
            || prev.score.is_nan()
            || !lower
            || !known(&alt.label)
            || prev.ink.len() != 1
        {
            continue;
        }
        let InkRange { stroke, start, end } = prev.ink[0];
        let points = &line.strokes[stroke as usize].points;
        let end = (end as usize).min(points.len());
        let solo = Ink {
            strokes: vec![Stroke {
                points: points[(start as usize).min(end)..end].to_vec(),
            }],
        };
        let solo = reader.recognize(&solo, 1)?;
        if !solo.partial
            && solo
                .candidates
                .first()
                .is_some_and(|s| s.latex == alt.label && s.unassigned.is_empty())
        {
            choice = candidate;
        }
        break;
    }
    let mut chosen = choice.clone();
    for (s, o) in chosen.symbols.iter_mut().zip(symbols) {
        s.ink = o.ink.clone();
    }
    Ok(Some(chosen))
}

// A widely spaced operator can split an equation into text and maths.
// The page can leave the curled brace unresolved or read it as a symbol
// in a spurious fragment. Exclude only the brace and reassign all other ink.
// A descender may cross the center, but each stroke must clearly belong
// to one half. Check for collisions before reading the two rows separately.
fn recover_pair(
    reader: &dyn SystemReader,
    ink: &Ink,
    index: usize,
    bounds: &[Bounds],
    merged: Option<&MathRegion>,
) -> Result<Option<Rows>, Error> {
    let Bounds { top, bottom, .. } = bounds[index];
    let height = bottom - top;
    let middle = (top + bottom) / 2.;
    let center = |b: &Bounds| (b.top + b.bottom) / 2.;
    let mut centers = Vec::new();
    for (id, b) in bounds.iter().enumerate() {
        if id == index {
            continue;
        }
        let c = center(b);
        if c < top - 0.15 * height || c > bottom + 0.15 * height {
            return Ok(None);
        }
        centers.push(c);
    }
    // The brace can reach down to a descender of the lower row, so its
    // middle need not fall halfway between the rows. Keep a clear margin
    // around the middle, or else around the middle of the empty band of
    // stroke centers that contains it, if that point is in the middle half.
    // Either way, each stroke goes to the side of the middle it is on.
    let above = max(centers.iter().copied().filter(|&c| c < middle));
    let below = min(centers.iter().copied().filter(|&c| c >= middle));
    let margin = 0.08 * height;
    let clear = middle - above >= margin && below - middle >= margin;
    if !clear
        && (below - above < 2. * margin || ((above + below) / 2. - middle).abs() > 0.25 * height)
    {
        return Ok(None);
    }
    let mut rows = [Vec::new(), Vec::new()];
    for (id, b) in bounds.iter().enumerate() {
        if id != index {
            rows[usize::from(center(b) >= middle)].push(id as u32);
        }
    }
    if rows.iter().any(|ids| !(4..=30).contains(&ids.len())) {
        return Ok(None);
    }
    if let Some(merged) = merged {
        // A single page region needs independent evidence for both rows.
        // Candidate references are local to the region, even for interleaved ink.
        let Some(best) = merged.result.as_ref().and_then(|r| r.candidates.first()) else {
            return Ok(None);
        };
        let equals: Vec<_> = best.symbols.iter().filter(|s| s.label == "=").collect();
        if equals.len() != 2
            || !rows.iter().all(|ids| {
                equals.iter().any(|s| {
                    !s.ink.is_empty()
                        && s.ink.iter().all(|r| {
                            merged
                                .strokes
                                .get(r.stroke as usize)
                                .is_some_and(|id| ids.contains(id))
                        })
                })
            })
        {
            return Ok(None);
        }
    }
    for &i in &rows[0] {
        for &j in &rows[1] {
            let (a, b) = (bounds[i as usize], bounds[j as usize]);
            // Distant columns can overlap vertically. Never relax the check
            // where the strokes could touch or for an unresolved page.
            let overlap = a.bottom - b.top;
            if overlap <= 0.08 * height {
                continue;
            }
            let gap = (b.left - a.right).max(a.left - b.right);
            if merged.is_none() || overlap > gap || overlap > height / 2. {
                return Ok(None);
            }
        }
    }
    let Some(mut pair) = read_rows(reader, ink, &rows)? else {
        return Ok(None);
    };
    for i in 0..2 {
        let line = sub_ink(ink, &pair[i].0);
        if let Some(choice) = review_joined_variable(reader, &line, &pair[i].1, &pair[1 - i].1)? {
            pair[i].1 = choice;
            break;
        }
    }
    Ok(Some(pair))
}

fn read_pair(
    reader: &dyn SystemReader,
    ink: &Ink,
    frame: &Frame,
    page: Option<&MathPage>,
) -> Result<Option<Rows>, Error> {
    let owned;
    let page = match page {
        Some(page) => page,
        None => {
            owned = reader.recognize_page(ink, ROW_CANDIDATES)?;
            &owned
        }
    };
    let (layout, math) = (&page.layout, &page.math);
    let (index, bounds) = (frame.index, &frame.bounds);
    let n = ink.strokes.len();
    if frame.pair_only
        && math.len() == 1
        && layout.unresolved.is_empty()
        && !layout.overflow
        && !math[0].result.as_ref().is_some_and(|r| r.partial)
        && math[0].strokes.len() == n
        && (0..n as u32).all(|id| math[0].strokes.contains(&id))
    {
        return recover_pair(reader, ink, index, bounds, Some(&math[0]));
    }
    let index32 = index as u32;
    if frame.pair_only
        && layout.unresolved.iter().any(|&id| id != index32)
        && (layout.unresolved.contains(&index32)
            || math.iter().any(|row| row.strokes.contains(&index32)))
    {
        return recover_pair(reader, ink, index, bounds, None);
    }
    if math.len() != 2 || layout.unresolved.len() != 1 || layout.unresolved[0] != index32 {
        return Ok(None);
    }
    let mut remaining: BTreeSet<u32> = (0..n as u32).filter(|&id| id != index32).collect();
    for row in math {
        for id in &row.strokes {
            if !remaining.remove(id) {
                return Ok(None);
            }
        }
    }
    if remaining.len() > 1 {
        return Ok(None);
    }
    let Bounds { top, bottom, .. } = bounds[index];
    let middle = (top + bottom) / 2.;
    let mut pair: Rows = Vec::with_capacity(2);
    for (i, row) in math.iter().enumerate() {
        let Some(result) = &row.result else {
            return Ok(None);
        };
        let Some(best) = result.candidates.first() else {
            return Ok(None);
        };
        if row.strokes.is_empty() || result.partial || !best.latex.contains('=') {
            return Ok(None);
        }
        if frame.pair_only || !remaining.is_empty() {
            // Both a curled brace and a retry require a complete equation
            // on each side of the middle of the brace.
            if !(4..=30).contains(&row.strokes.len())
                || !best.unassigned.is_empty()
                || !one_equation(&best.latex)
            {
                return Ok(None);
            }
            let first = min(row.strokes.iter().map(|&id| bounds[id as usize].top));
            let last = max(row.strokes.iter().map(|&id| bounds[id as usize].bottom));
            let y = (first + last) / 2.;
            let slack = ((last - first) / 4.).min((bottom - top) / 10.);
            let outside = if i == 0 {
                y < top - slack || y >= middle
            } else {
                y <= middle || y > bottom + slack
            };
            if outside {
                return Ok(None);
            }
        }
        pair.push((row.strokes.clone(), best.clone()));
    }
    let Some(&missing) = remaining.iter().next() else {
        return Ok(Some(pair));
    };

    // A page region can omit one arc of a letter. Retry just that row
    // in pen order and require the decoder to join the overlapping ink.
    let b = bounds[missing as usize];
    let side = if b.bottom < middle {
        0
    } else if b.top > middle {
        1
    } else {
        return Ok(None);
    };
    if math[side].strokes.len() >= 30 {
        return Ok(None);
    }
    let mut ids = math[side].strokes.clone();
    ids.push(missing);
    ids.sort_unstable();
    let local = ids.iter().position(|&id| id == missing).unwrap() as u32;
    let partners: BTreeSet<u32> = ids
        .iter()
        .enumerate()
        .filter(|&(_, &id)| {
            let o = bounds[id as usize];
            id != missing
                && o.left < b.right
                && b.left < o.right
                && o.top < b.bottom
                && b.top < o.bottom
        })
        .map(|(i, _)| i as u32)
        .collect();
    if partners.is_empty() {
        return Ok(None);
    }
    let length = ink.strokes[missing as usize].points.len() as u32;
    let Some(mut revised) = read_rows(reader, ink, std::slice::from_ref(&ids))? else {
        return Ok(None);
    };
    let (ids, revised) = revised.remove(0);
    let joins = revised.symbols.iter().any(|s| {
        s.ink
            .iter()
            .any(|r| r.stroke == local && r.start == 0 && r.end == length)
            && s.ink.iter().any(|r| partners.contains(&r.stroke))
    });
    if !joins {
        return Ok(None);
    }
    pair[side] = (ids, revised);
    Ok(Some(pair))
}

/// Read `ink` as a system of equations with any [`SystemReader`]: complete
/// equations in page order, or `None` to read an ordinary formula.
pub fn read_system(reader: &dyn SystemReader, ink: &Ink) -> Result<Option<MathSystem>, Error> {
    let Some(frame) = possible_brace(ink) else {
        return Ok(None);
    };
    let recorder = Recorder {
        inner: reader,
        seen: RefCell::new(None),
    };
    let reader: &dyn SystemReader = &recorder;
    let system = |rows: Option<Rows>| {
        let rows = rows?;
        let (version, vocabulary, model) = recorder.seen.borrow().clone()?;
        Some(MathSystem {
            brace: frame.index as u32,
            rows: rows
                .into_iter()
                .map(|(strokes, candidate)| SystemRow {
                    strokes,
                    result: MathRecognition {
                        version,
                        vocabulary: vocabulary.clone(),
                        partial: false,
                        model: model.clone(),
                        candidates: vec![candidate],
                    },
                })
                .collect(),
        })
    };
    if let Some(rows) = by_boxes(reader, ink, &frame)? {
        return Ok(system(Some(rows)));
    }
    // Only when the first rule finds no system: rows on stroke cores, for
    // a descender reaching into the next row, a fraction in a row or rows
    // of different heights, with any brace.
    if ink.strokes.len() < 13 {
        return Ok(None);
    }
    // The page as written first, then the most compact slope.
    let rows = match separate_rows(&frame.bounds, frame.index, Bands::Cores) {
        Some(rows) if !rows.is_empty() => read_rows(reader, ink, &rows)?,
        _ => match projected_rows(ink, &frame, Bands::Cores) {
            Some((slope, rows)) if slope != 0. => read_rows(reader, &project(ink, slope), &rows)?,
            _ => None,
        },
    };
    Ok(system(rows))
}

/// The page with `slope` taken out of every point's height, for reading
/// rows found at that slope. The input ink is not changed.
fn project(ink: &Ink, slope: f64) -> Ink {
    Ink {
        strokes: ink
            .strokes
            .iter()
            .map(|s| Stroke {
                points: s
                    .points
                    .iter()
                    .map(|p| Point {
                        y: (p.y as f64 - slope * p.x as f64) as f32,
                        ..*p
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// The first rule: rows separated by white space between whole strokes,
/// two rows from the page reader or a geometric split.
fn by_boxes(reader: &dyn SystemReader, ink: &Ink, frame: &Frame) -> Result<Option<Rows>, Error> {
    let rows = separate_rows(&frame.bounds, frame.index, Bands::Boxes);
    if frame.pair_only {
        return Ok(if rows.is_none() {
            read_pair(reader, ink, frame, None)?
        } else {
            None
        });
    }
    let mut page = None;
    match &rows {
        Some(rows) if !rows.is_empty() => {
            if let Some(equations) = read_rows(reader, ink, rows)? {
                return Ok(Some(equations));
            }
        }
        None if ink.strokes.len() <= 61 => {
            let read = reader.recognize_page(ink, ROW_CANDIDATES)?;
            if let Some(pair) = read_pair(reader, ink, frame, Some(&read))? {
                return Ok(Some(pair));
            }
            page = Some(read);
        }
        _ => {}
    }

    // At least three groups of four strokes plus the brace. Retry at most
    // once, without changing the original points or their pen order.
    let retry = if ink.strokes.len() < 13 {
        None
    } else {
        projected_rows(ink, frame, Bands::Boxes)
    };
    if let Some((slope, rows)) = retry.as_ref().filter(|(slope, _)| *slope != 0.) {
        return read_rows(reader, &project(ink, *slope), rows);
    }
    // The page can split a row at a wide operator, depending on the pen
    // order. If it did not find two regions, a sharp brace over at most
    // two bands of ink, with no larger system at any slope, is evidence
    // enough to split its rows geometrically. Each must still read as a
    // complete equation. Two inconsistent regions stay unread.
    let Some(page) = page else { return Ok(None) };
    // Two regions that leave only the brace unresolved are the page's own
    // answer. A region that absorbed the brace, or other unresolved ink
    // (a minus sign split off at a wide operator), is no evidence against
    // the geometry.
    let brace = frame.index as u32;
    if retry.is_some()
        || (page.math.len() == 2
            && !page.math.iter().any(|m| m.strokes.contains(&brace))
            && page.layout.unresolved.iter().all(|&id| id == brace))
    {
        return Ok(None);
    }
    recover_pair(reader, ink, frame.index, &frame.bounds, None)
}

#[cfg(test)]
mod tests;

/// Version of the maths system result contract.
pub const MATH_SYSTEM_VERSION: u32 = 1;

#[cfg(feature = "serde")]
mod wire {
    use super::{MathSystem, SystemRow, MATH_SYSTEM_VERSION};
    use crate::Model;
    use serde::ser::Error as _;
    use serde::{Serialize, Serializer};

    #[derive(Serialize)]
    struct SystemRef<'a> {
        kind: &'a str,
        version: u32,
        vocabulary: &'a str,
        partial: bool,
        model: &'a Model,
        brace: u32,
        rows: &'a [SystemRow],
        latex: String,
        mathml: String,
    }

    impl Serialize for MathSystem {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            let first = self
                .rows
                .first()
                .ok_or_else(|| S::Error::custom("a system has rows"))?;
            if !(2..=6).contains(&self.rows.len())
                || self.rows.iter().any(|r| {
                    r.result.candidates.len() != 1
                        || r.result.partial
                        || r.result.vocabulary != first.result.vocabulary
                        || r.result.model != first.result.model
                        || r.strokes.contains(&self.brace)
                })
            {
                return Err(S::Error::custom(
                    "a system has two to six final rows of one model, without the brace",
                ));
            }
            SystemRef {
                kind: "math-system",
                version: MATH_SYSTEM_VERSION,
                vocabulary: &first.result.vocabulary,
                partial: false,
                model: &first.result.model,
                brace: self.brace,
                rows: &self.rows,
                latex: self.latex(),
                mathml: self.mathml(),
            }
            .serialize(serializer)
        }
    }
}
