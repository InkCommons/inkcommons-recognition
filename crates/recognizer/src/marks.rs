//! Delayed diacritic marks: move an accent, i dot, t bar or cedilla written
//! after the rest of a word to just after the stroke it belongs to.
//!
//! Children and many adults finish a word before adding its marks. Models
//! trained on ink where each mark follows its letter link such a late mark
//! poorly to a letter far back in time. [`delayed_marks`] returns a new
//! writing order made of point ranges of the original strokes. It never
//! edits points. Recognition runs on [`StrokeOrder::apply`] and maps every
//! ink range back with [`StrokeOrder::restore`].
//!
//! See docs/spec/delayed-marks.md for the rules and their thresholds.

use crate::{Ink, InkRange, Point, Stroke};

/// Change when the detection rules or thresholds change.
pub const MARKS_VERSION: u32 = 1;

/// A mark is at most this tall, in units of the line scale.
const MAX_HEIGHT: f64 = 1.0;
/// Long t bars may cross two letters.
const MAX_WIDTH: f64 = 2.0;
/// Path length limit. Long or doubled accents stay below it.
const MAX_LENGTH: f64 = 3.0;
/// A host draws at least this many times the mark's path length.
const HOST_RATIO: f64 = 4.0 / 3.0;
/// Horizontal slack for overlap and for "further right", in line scale.
const SLACK: f64 = 0.25;
/// When splitting, the host is cut where it first passes this far right of
/// the mark centre, roughly the end of the marked letter.
const SPLIT_AHEAD: f64 = 0.3;
/// Never cut off less than this much host path length.
const MIN_TAIL: f64 = 1.0;
/// Quantiles of the arc-length weighted vertical ink distribution.
/// Weight of horizontal offsets when choosing the nearest host.
const HORIZONTAL_WEIGHT: f64 = 2.0;
const SCALE_QUANTILES: (f64, f64) = (0.1, 0.9);

/// How to reorder delayed marks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "lowercase")
)]
pub enum MarkOrder {
    /// Keep the original writing order.
    #[default]
    Off,
    /// Move each delayed mark after its whole host stroke.
    Strokes,
    /// Also cut a connected host just after the marked letter and insert
    /// the mark there, as in most training hands.
    Split,
}

/// Points `[start, end)` of one original stroke.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Piece {
    pub stroke: u32,
    pub start: u32,
    pub end: u32,
}

/// Writing order used for recognition: a sequence of pieces that together
/// cover every original point exactly once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrokeOrder {
    pieces: Vec<Piece>,
}

fn whole(ink: &Ink, stroke: usize) -> Piece {
    Piece {
        stroke: stroke as u32,
        start: 0,
        end: ink.strokes[stroke].points.len() as u32,
    }
}

impl StrokeOrder {
    pub fn identity(ink: &Ink) -> Self {
        Self {
            pieces: (0..ink.strokes.len()).map(|s| whole(ink, s)).collect(),
        }
    }

    /// Whole strokes in the given order. Expects a permutation of all
    /// stroke indices of `ink`.
    pub fn from_order(ink: &Ink, order: &[u32]) -> Option<Self> {
        let mut seen = vec![false; ink.strokes.len()];
        if order.len() != seen.len() {
            return None;
        }
        for &i in order {
            if std::mem::replace(seen.get_mut(i as usize)?, true) {
                return None;
            }
        }
        Some(Self {
            pieces: order.iter().map(|&s| whole(ink, s as usize)).collect(),
        })
    }

    /// Pieces in the given order. Expects the pieces to cover every point of
    /// every stroke of `ink` exactly once, each stroke in increasing order.
    pub fn from_pieces(ink: &Ink, pieces: Vec<Piece>) -> Option<Self> {
        let mut next = vec![0u32; ink.strokes.len()];
        let mut seen = vec![false; ink.strokes.len()];
        for p in &pieces {
            let s = p.stroke as usize;
            if *next.get(s)? != p.start || p.end < p.start {
                return None;
            }
            if p.end as usize > ink.strokes[s].points.len() {
                return None;
            }
            next[s] = p.end;
            seen[s] = true;
        }
        let complete = next
            .iter()
            .zip(&ink.strokes)
            .zip(&seen)
            .all(|((&n, stroke), &seen)| seen && n as usize == stroke.points.len());
        complete.then_some(Self { pieces })
    }

    pub fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    /// Original stroke of each piece in recognition order.
    pub fn strokes(&self) -> Vec<u32> {
        self.pieces.iter().map(|p| p.stroke).collect()
    }

    pub fn is_identity(&self) -> bool {
        self.pieces
            .iter()
            .enumerate()
            .all(|(k, p)| k == p.stroke as usize && p.start == 0)
            && self.pieces.windows(2).all(|w| w[0].stroke != w[1].stroke)
    }

    /// Copy the pieces as strokes in recognition order. Points are unchanged.
    ///
    /// # Panics
    /// Panics if a piece lies outside `ink`.
    pub fn apply(&self, ink: &Ink) -> Ink {
        Ink {
            strokes: self
                .pieces
                .iter()
                .map(|p| Stroke {
                    points: ink.strokes[p.stroke as usize].points[p.start as usize..p.end as usize]
                        .to_vec(),
                })
                .collect(),
        }
    }

    /// Map a range of the reordered ink back to the original ink. Ranges
    /// must lie within one piece, as decoder spans do.
    pub fn restore(&self, range: InkRange) -> InkRange {
        let piece = self.pieces[range.stroke as usize];
        InkRange {
            stroke: piece.stroke,
            start: piece.start + range.start,
            end: piece.start + range.end,
        }
    }

    /// Map ranges back and join ranges that became adjacent on one stroke.
    pub fn restore_all(&self, ranges: &mut Vec<InkRange>) {
        let mut out: Vec<InkRange> = Vec::with_capacity(ranges.len());
        for range in ranges.drain(..).map(|r| self.restore(r)) {
            match out.last_mut() {
                Some(last) if last.stroke == range.stroke && last.end == range.start => {
                    last.end = range.end;
                }
                _ => out.push(range),
            }
        }
        *ranges = out;
    }
}

#[derive(Clone, Copy)]
struct Shape {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
    length: f64,
}

impl Shape {
    fn of(points: &[Point]) -> Option<Self> {
        let first = points.first()?;
        let mut s = Self {
            left: f64::from(first.x),
            right: f64::from(first.x),
            top: f64::from(first.y),
            bottom: f64::from(first.y),
            length: 0.0,
        };
        for p in points {
            let (x, y) = (f64::from(p.x), f64::from(p.y));
            s.left = s.left.min(x);
            s.right = s.right.max(x);
            s.top = s.top.min(y);
            s.bottom = s.bottom.max(y);
        }
        s.length = points.windows(2).map(|w| distance(w[0], w[1])).sum();
        Some(s)
    }

    fn width(&self) -> f64 {
        self.right - self.left
    }

    fn height(&self) -> f64 {
        self.bottom - self.top
    }

    fn centre(&self) -> (f64, f64) {
        (
            (self.left + self.right) / 2.0,
            (self.top + self.bottom) / 2.0,
        )
    }
}

// Only IEEE-exact operations, so native and wasm32 builds agree bit for bit.
fn distance(a: Point, b: Point) -> f64 {
    let dx = f64::from(b.x) - f64::from(a.x);
    let dy = f64::from(b.y) - f64::from(a.y);
    (dx * dx + dy * dy).sqrt()
}

/// Approximate body height: spread of the central 80% of the ink, weighted
/// by arc length. Ascenders and marks barely move it. Returns `None` for
/// ink without a usable extent.
fn line_scale(ink: &Ink, shapes: &[Option<Shape>]) -> Option<f64> {
    let mut weighted = Vec::new();
    for stroke in &ink.strokes {
        for (i, p) in stroke.points.iter().enumerate() {
            let before = i
                .checked_sub(1)
                .map_or(0.0, |j| distance(stroke.points[j], *p) / 2.0);
            let after = stroke
                .points
                .get(i + 1)
                .map_or(0.0, |q| distance(*p, *q) / 2.0);
            if before + after > 0.0 {
                weighted.push((f64::from(p.y), before + after));
            }
        }
    }
    let total: f64 = weighted.iter().map(|w| w.1).sum();
    if total.is_nan() || total <= 0.0 || !total.is_finite() {
        return None;
    }
    weighted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let quantile = |q: f64| {
        let mut sum = 0.0;
        for &(y, w) in &weighted {
            sum += w;
            if sum >= q * total {
                return y;
            }
        }
        weighted[weighted.len() - 1].0
    };
    let scale = quantile(SCALE_QUANTILES.1) - quantile(SCALE_QUANTILES.0);
    if scale > 0.0 {
        return Some(scale);
    }
    // Flat ink such as a single dash. Fall back to the whole extent.
    let shapes = shapes.iter().flatten();
    let extent = |lo: fn(&Shape) -> f64, hi: fn(&Shape) -> f64| {
        shapes.clone().map(hi).fold(f64::MIN, f64::max)
            - shapes.clone().map(lo).fold(f64::MAX, f64::min)
    };
    [
        extent(|s| s.top, |s| s.bottom),
        extent(|s| s.left, |s| s.right),
    ]
    .into_iter()
    .find(|v| *v > 0.0)
}

fn nearest_squared(points: &[Point], (x, y): (f64, f64)) -> f64 {
    points
        .iter()
        .map(|p| {
            // Marks sit above or below their letter: weigh horizontal offsets.
            let dx = HORIZONTAL_WEIGHT * (f64::from(p.x) - x);
            let dy = f64::from(p.y) - y;
            dx * dx + dy * dy
        })
        .fold(f64::INFINITY, f64::min)
}

/// Find delayed marks in one line of ink in screen coordinates (y down)
/// and return a writing order with each one just after its host.
///
/// A later stroke `m` is a delayed mark of an earlier stroke `h` when
///
/// 1. `m` is small relative to the line scale (`line_scale` in the source):
///    at most 1.0 tall, 2.0 wide and 3.0 long;
/// 2. `h` is not itself a moved mark, draws at least 4/3 of `m`'s path
///    length, and its horizontal extent, widened by 0.25, contains the
///    centre of `m`. Among such strokes `h` has the point nearest to that
///    centre, the earliest on ties;
/// 3. the pen went further right before writing `m`: some non-empty stroke
///    written between `h` and `m` has its centre more than 0.25 right of the
///    centre of `m`. With [`MarkOrder::Split`] it is enough that `h` itself
///    extends more than 0.3 right of that centre.
///
/// [`MarkOrder::Strokes`] inserts marks after their whole host, from left
/// to right. [`MarkOrder::Split`] cuts the host before its first point more
/// than 0.3 right of each mark centre and inserts the mark there. All other
/// strokes keep their relative order, so marks written first or right after
/// their letter are unchanged. Empty strokes never move. Ink with
/// non-finite or degenerate coordinates keeps its order.
pub fn delayed_marks(ink: &Ink, mode: MarkOrder) -> StrokeOrder {
    match analyse(ink, mode) {
        Some(found) if found.host.iter().any(Option::is_some) => found.order(ink),
        _ => StrokeOrder::identity(ink),
    }
}

/// [`delayed_marks`] and [`detect`] from a single analysis.
pub fn delayed_marks_with_hosts(ink: &Ink, mode: MarkOrder) -> (StrokeOrder, Vec<Option<u32>>) {
    match analyse(ink, mode) {
        Some(found) if found.host.iter().any(Option::is_some) => {
            let hosts = found.host.iter().map(|h| h.map(|h| h as u32)).collect();
            (found.order(ink), hosts)
        }
        _ => (StrokeOrder::identity(ink), vec![None; ink.strokes.len()]),
    }
}

/// The host stroke of each delayed mark found by [`delayed_marks`], or
/// `None` for strokes that stay in place.
pub fn detect(ink: &Ink, mode: MarkOrder) -> Vec<Option<u32>> {
    analyse(ink, mode).map_or_else(
        || vec![None; ink.strokes.len()],
        |found| found.host.iter().map(|h| h.map(|h| h as u32)).collect(),
    )
}

/// Marks written before their letter, such as an i dot drawn before the
/// word: for each stroke, the later stroke it belongs to, or `None`.
///
/// A stroke `m` is an early mark of the next non-empty stroke `h` when
///
/// 1. `m` is small, as for [`delayed_marks`];
/// 2. `h` draws at least 4/3 of `m`'s path length and has points strictly
///    left and right of the centre of `m`;
/// 3. the previous non-empty stroke, if any, does not reach within 0.25
///    of that centre, so `m` is not already a mark of an earlier stroke.
///
/// Moving each early mark just after its host gives the order of a mark
/// written after its letter's stroke. See docs/spec/delayed-marks.md.
pub fn early_marks(ink: &Ink) -> Vec<Option<u32>> {
    let n = ink.strokes.len();
    let mut host = vec![None; n];
    if n < 2
        || n > u32::MAX as usize
        || ink
            .strokes
            .iter()
            .flat_map(|s| &s.points)
            .any(|p| !p.x.is_finite() || !p.y.is_finite())
    {
        return host;
    }
    let shapes: Vec<Option<Shape>> = ink.strokes.iter().map(|s| Shape::of(&s.points)).collect();
    let Some(scale) = line_scale(ink, &shapes) else {
        return host;
    };
    let slack = SLACK * scale;
    for m in 0..n {
        let Some(mark) = shapes[m] else { continue };
        if mark.height() > MAX_HEIGHT * scale
            || mark.width() > MAX_WIDTH * scale
            || mark.length > MAX_LENGTH * scale
        {
            continue;
        }
        let centre = mark.centre().0;
        let Some(h) = (m + 1..n).find(|&k| shapes[k].is_some()) else {
            continue;
        };
        let body = shapes[h].unwrap();
        let straddles = body.length > 0.0
            && body.length >= HOST_RATIO * mark.length
            && body.left < centre
            && centre < body.right;
        let over_previous = (0..m)
            .rev()
            .find_map(|k| shapes[k])
            .is_some_and(|p| centre >= p.left - slack && centre <= p.right + slack);
        if straddles && !over_previous {
            host[m] = Some(h as u32);
        }
    }
    // A host stays in place: drop chains of small strokes.
    let moved: Vec<bool> = host.iter().map(Option::is_some).collect();
    for h in &mut host {
        if h.is_some_and(|h| moved[h as usize]) {
            *h = None;
        }
    }
    host
}

/// Writing order with each early mark ([`early_marks`]) just after its host,
/// as whole strokes. Identity when there is none.
pub fn early_marks_order(ink: &Ink) -> StrokeOrder {
    let host = early_marks(ink);
    let mut order = Vec::with_capacity(ink.strokes.len());
    for s in 0..ink.strokes.len() {
        if host[s].is_some() {
            continue;
        }
        order.push(s as u32);
        order.extend(
            (0..s)
                .filter(|&m| host[m] == Some(s as u32))
                .map(|m| m as u32),
        );
    }
    StrokeOrder::from_order(ink, &order).unwrap_or_else(|| StrokeOrder::identity(ink))
}

struct Analysis {
    shapes: Vec<Option<Shape>>,
    scale: f64,
    split: bool,
    host: Vec<Option<usize>>,
}

fn analyse(ink: &Ink, mode: MarkOrder) -> Option<Analysis> {
    let n = ink.strokes.len();
    if mode == MarkOrder::Off
        || n < 2
        || n > u32::MAX as usize
        || ink
            .strokes
            .iter()
            .any(|s| s.points.len() > u32::MAX as usize)
        || ink
            .strokes
            .iter()
            .flat_map(|s| &s.points)
            .any(|p| !p.x.is_finite() || !p.y.is_finite())
    {
        return None;
    }
    let shapes: Vec<Option<Shape>> = ink.strokes.iter().map(|s| Shape::of(&s.points)).collect();
    let scale = line_scale(ink, &shapes)?;
    let split = mode == MarkOrder::Split;
    let slack = SLACK * scale;
    let ahead = SPLIT_AHEAD * scale;
    let mut host: Vec<Option<usize>> = vec![None; n];
    let small = |s: &Shape| {
        s.height() <= MAX_HEIGHT * scale
            && s.width() <= MAX_WIDTH * scale
            && s.length <= MAX_LENGTH * scale
    };
    for m in 0..n {
        let Some(mark) = shapes[m] else { continue };
        if !small(&mark) {
            continue;
        }
        let centre = mark.centre();
        let eligible = |h: usize| {
            shapes[h].is_some_and(|body| {
                host[h].is_none()
                    && body.length > 0.0
                    && body.length >= HOST_RATIO * mark.length
                    && centre.0 >= body.left - slack
                    && centre.0 <= body.right + slack
            })
        };
        // A mark right after a stroke it overlaps, such as the second bar of
        // a capital E, is already in place. Only a split can move it.
        let previous = (0..m).rev().find(|&k| shapes[k].is_some());
        let overlaps = |p: usize| {
            shapes[p]
                .is_some_and(|s| host[p].is_none() && s.left <= mark.right && mark.left <= s.right)
        };
        let h = if let Some(p) = previous.filter(|&p| eligible(p) || overlaps(p)) {
            if !eligible(p) {
                continue;
            }
            p
        } else {
            let mut best: Option<(f64, usize)> = None;
            for h in (0..m).filter(|&h| eligible(h)) {
                let d = nearest_squared(&ink.strokes[h].points, centre);
                if best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, h));
                }
            }
            let Some((_, h)) = best else { continue };
            h
        };
        // Sibling marks over the same host, such as the other bar of a
        // slanted capital I, do not show that the pen moved on.
        let body = shapes[h].unwrap();
        let later = shapes[h + 1..m].iter().flatten().any(|s| {
            let sibling = small(s) && s.left <= body.right && body.left <= s.right;
            s.centre().0 > centre.0 + slack && !sibling
        });
        let inside = split && shapes[h].is_some_and(|s| s.right > centre.0 + ahead);
        if later || inside {
            host[m] = Some(h);
        }
    }
    Some(Analysis {
        shapes,
        scale,
        split,
        host,
    })
}

impl Analysis {
    fn order(&self, ink: &Ink) -> StrokeOrder {
        let Self {
            shapes,
            scale,
            split,
            host,
        } = self;
        let (scale, split) = (*scale, *split);
        let ahead = SPLIT_AHEAD * scale;
        let n = ink.strokes.len();
        let mut pieces = Vec::with_capacity(n);
        for h in 0..n {
            if host[h].is_some() {
                continue;
            }
            let mut marks: Vec<usize> = (h + 1..n).filter(|&m| host[m] == Some(h)).collect();
            let x = |m: usize| shapes[m].unwrap().centre().0;
            marks.sort_by(|&a, &b| x(a).total_cmp(&x(b)).then(a.cmp(&b)));
            let points = &ink.strokes[h].points;
            let len = points.len() as u32;
            let mut start = 0;
            for m in marks {
                let cut = if split {
                    let limit = x(m) + ahead;
                    // Letters such as c and o start on their right. Cut where
                    // the pen leaves the marked letter for the last time.
                    let k = points
                        .iter()
                        .rposition(|p| f64::from(p.x) <= limit)
                        .map_or(0, |k| k as u32 + 1)
                        .clamp(start.max(1), len);
                    // A short exit stroke left on its own reads as punctuation.
                    let tail: f64 = points[k as usize - 1..]
                        .windows(2)
                        .map(|w| distance(w[0], w[1]))
                        .sum();
                    if tail < MIN_TAIL * scale {
                        len
                    } else {
                        k
                    }
                } else {
                    len
                };
                if cut > start {
                    pieces.push(Piece {
                        stroke: h as u32,
                        start,
                        end: cut,
                    });
                    start = cut;
                }
                pieces.push(whole(ink, m));
            }
            if start < len || len == 0 {
                pieces.push(Piece {
                    stroke: h as u32,
                    start,
                    end: len,
                });
            }
        }
        StrokeOrder { pieces }
    }
}
