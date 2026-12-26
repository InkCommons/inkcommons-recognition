//! Synthetic braced systems: rows written by the InkCommons Cursive formula
//! layout in a given hand, and a hand-authored mark to their left. Used by
//! `tests/systems.rs` (model-free) and `examples/system_count.rs` (with the
//! public preview model). Synthetic ink only.
#![allow(dead_code)]
use inkcommons_cursive::{layout_formula_latex, FormulaOptions, FrenchHand};
use inkcommons_recognizer::{Ink, Point, Stroke};

/// Ink units per formula unit, and the row pitch in formula units, as in
/// the site's `recognition/build/system-braces.cjs`.
const UNIT: f64 = 40.;
const PITCH: f64 = 1.75;

/// A mark written to the left of the rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Slightly S-shaped: the upper arm curls left past its shoulder, the
    /// lower arm swings far right before its end.
    SBrace,
    /// A sharp cusp between two short stems.
    PlainBrace,
    /// A round parenthesis.
    Parenthesis,
    /// An angle bracket.
    Angle,
    /// A rounded brace: both ends curl left past its middle indentation.
    CurledBrace,
}

impl Mark {
    /// The marks of the first two- and three-row checks. The curled brace
    /// is tested on its own, so these counts stay as they were.
    pub const ALL: [Mark; 4] = [
        Mark::SBrace,
        Mark::PlainBrace,
        Mark::Parenthesis,
        Mark::Angle,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Mark::SBrace => "S-shaped brace",
            Mark::PlainBrace => "plain brace",
            Mark::Parenthesis => "parenthesis",
            Mark::Angle => "angle bracket",
            Mark::CurledBrace => "curled brace",
        }
    }

    pub fn is_brace(self) -> bool {
        matches!(self, Mark::SBrace | Mark::PlainBrace | Mark::CurledBrace)
    }

    /// Outline in a unit box, x right and y down, top to bottom.
    fn outline(self) -> Vec<(f64, f64)> {
        match self {
            Mark::SBrace => vec![
                (0.8, 0.),
                (0.45, 0.03),
                (0.2, 0.08),
                (0.15, 0.14),
                (0.25, 0.2),
                (0.45, 0.27),
                (0.5, 0.33),
                (0.4, 0.39),
                (0.2, 0.44),
                (0.02, 0.48),
                (0., 0.49),
                (0.15, 0.5),
                (0.5, 0.53),
                (0.85, 0.58),
                (0.95, 0.64),
                (0.9, 0.72),
                (0.88, 0.82),
                (0.92, 0.92),
                (1., 1.),
            ],
            Mark::PlainBrace => vec![
                (1., 0.),
                (0.6, 0.04),
                (0.45, 0.12),
                (0.45, 0.36),
                (0.3, 0.45),
                (0., 0.5),
                (0.3, 0.55),
                (0.45, 0.64),
                (0.45, 0.88),
                (0.6, 0.96),
                (1., 1.),
            ],
            Mark::Parenthesis => (0..=12)
                .map(|i| {
                    let y = i as f64 / 12.;
                    (1. - (std::f64::consts::PI * y).sin(), y)
                })
                .collect(),
            Mark::Angle => vec![(1., 0.), (0., 0.5), (1., 1.)],
            Mark::CurledBrace => vec![
                (1., 0.),
                (0.6, 0.01),
                (0.25, 0.04),
                (0.05, 0.09),
                (0., 0.15),
                (0.15, 0.21),
                (0.45, 0.27),
                (0.65, 0.33),
                (0.6, 0.4),
                (0.4, 0.46),
                (0.3, 0.5),
                (0.4, 0.54),
                (0.6, 0.6),
                (0.65, 0.67),
                (0.45, 0.73),
                (0.15, 0.79),
                (0., 0.85),
                (0.05, 0.91),
                (0.25, 0.96),
                (0.6, 0.99),
                (1., 1.),
            ],
        }
    }
}

/// When the mark is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    First,
    Middle,
    Last,
}

impl Order {
    pub const ALL: [Order; 3] = [Order::First, Order::Middle, Order::Last];
}

/// One row as written: its strokes and canonical LaTeX.
#[derive(Clone, Debug)]
pub struct Row {
    pub strokes: Vec<Stroke>,
    pub latex: String,
    /// Lowest ink of the row without its descenders (y, g, j, p, q, f, z),
    /// in ink units: where a writer starts the next row.
    pub body_bottom: f64,
}

/// Letters whose descender can reach into the next row.
const DESCENDERS: [&str; 7] = ["y", "g", "j", "p", "q", "f", "z"];

/// Ink of a page and what each row should read.
pub struct Case {
    pub ink: Ink,
    pub mark: Option<u32>,
    /// Input stroke indices of each row, top to bottom.
    pub rows: Vec<Vec<u32>>,
    /// Canonical LaTeX of each row, top to bottom.
    pub latex: Vec<String>,
}

/// Write `latex` in `hand` as row `row` of a page.
pub fn row(latex: &str, hand: FrenchHand, seed: u64, row: usize) -> Row {
    let options = FormulaOptions {
        hand,
        ..FormulaOptions::default()
    };
    let gesture = layout_formula_latex(latex, seed, &options)
        .unwrap_or_else(|e| panic!("{latex} in {}: {e:?}", hand.name()));
    let mut strokes: Vec<Stroke> = Vec::new();
    let mut owner = None;
    let mut body_bottom = f64::NEG_INFINITY;
    for (k, p) in gesture.points.iter().enumerate() {
        let label = gesture
            .symbols
            .get(p.letter as usize)
            .map(|s| s.label.as_str());
        if !label.is_some_and(|l| DESCENDERS.contains(&l)) {
            body_bottom = body_bottom.max(60. + (p.y + PITCH * row as f64) * UNIT);
        }
        if p.pen_down == 0 || k == 0 || owner != Some(p.letter) {
            strokes.push(Stroke::default());
            owner = Some(p.letter);
        }
        strokes.last_mut().unwrap().points.push(Point {
            x: (60. + p.x * UNIT) as f32,
            y: (60. + (p.y + PITCH * row as f64) * UNIT) as f32,
            t: Some((p.time_ms + 4000. * row as f64) as f32),
            pressure: Some(p.pressure as f32),
        });
    }
    let canonical = inkcommons_math::latex::canonical(
        &inkcommons_math::latex::parse(latex).unwrap_or_else(|e| panic!("{latex}: {e:?}")),
    );
    Row {
        strokes,
        latex: canonical,
        body_bottom,
    }
}

/// Rows as a writer stacks them: each row starts `gap` formula units below
/// the previous row's ink, descenders aside, so a descender can reach into
/// the next row and a row with a fraction takes more room.
pub fn stacked(rows: &[Row], gap: f64) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::with_capacity(rows.len());
    for r in rows {
        let mut r = r.clone();
        if let Some(previous) = out.last() {
            let top = r
                .strokes
                .iter()
                .flat_map(|s| &s.points)
                .map(|p| p.y as f64)
                .fold(f64::INFINITY, f64::min);
            let shift = previous.body_bottom + gap * UNIT - top;
            for p in r.strokes.iter_mut().flat_map(|s| &mut s.points) {
                p.y = (p.y as f64 + shift) as f32;
            }
            r.body_bottom += shift;
        }
        out.push(r);
    }
    out
}

/// The mark over the rows' full height, as in a capture: it starts a
/// little below the first row's top and reaches past the last row.
fn mark_stroke(mark: Mark, rows: &[Row]) -> Stroke {
    let ys = rows
        .iter()
        .flat_map(|r| &r.strokes)
        .flat_map(|s| &s.points)
        .map(|p| p.y as f64);
    let (top, bottom) = ys.fold((f64::INFINITY, f64::NEG_INFINITY), |(t, b), y| {
        (t.min(y), b.max(y))
    });
    let height = 1.08 * (bottom - top);
    let (left, top, width) = (30., top + 0.06 * height, 0.1 * height);
    let outline = mark.outline();
    let mut points = Vec::new();
    for pair in outline.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        for k in 0..4 {
            let f = k as f64 / 4.;
            points.push((x0 + (x1 - x0) * f, y0 + (y1 - y0) * f));
        }
    }
    points.push(*outline.last().unwrap());
    Stroke {
        points: points
            .iter()
            .enumerate()
            .map(|(i, &(x, y))| Point {
                x: (left + x * width) as f32,
                y: (top + y * height) as f32,
                t: Some(20000. + 8. * i as f32),
                pressure: Some(0.5),
            })
            .collect(),
    }
}

/// A page of `rows` with `mark` drawn in `order`, or the rows alone.
pub fn page(rows: &[Row], mark: Option<(Mark, Order)>) -> Case {
    page_in(rows, mark, false)
}

/// As [`page`], with the rows written from the bottom row up when
/// `bottom_up`. Times follow the writing order.
pub fn page_in(rows: &[Row], mark: Option<(Mark, Order)>, bottom_up: bool) -> Case {
    let order: Vec<usize> = if bottom_up {
        (0..rows.len()).rev().collect()
    } else {
        (0..rows.len()).collect()
    };
    let mut ink = Ink::default();
    let mut ids = vec![Vec::new(); rows.len()];
    let mut at = None;
    let insert_after = match mark.map(|m| m.1) {
        Some(Order::First) => Some(0),
        Some(Order::Middle) => Some(1),
        Some(Order::Last) => Some(rows.len()),
        None => None,
    };
    for (w, &i) in order.iter().enumerate() {
        if insert_after == Some(w) {
            at = Some(ink.strokes.len() as u32);
            ink.strokes.push(mark_stroke(mark.unwrap().0, rows));
        }
        let start = ink.strokes.len() as u32;
        let shift = 4000. * (w as f32 - i as f32);
        ink.strokes.extend(rows[i].strokes.iter().map(|s| {
            Stroke {
                points: s
                    .points
                    .iter()
                    .map(|p| Point {
                        t: p.t.map(|t| t + shift),
                        ..*p
                    })
                    .collect(),
            }
        }));
        ids[i] = (start..ink.strokes.len() as u32).collect();
    }
    if insert_after == Some(rows.len()) {
        at = Some(ink.strokes.len() as u32);
        ink.strokes.push(mark_stroke(mark.unwrap().0, rows));
    }
    Case {
        ink,
        mark: at,
        rows: ids,
        latex: rows.iter().map(|r| r.latex.clone()).collect(),
    }
}

/// Two- and three-row systems, in the style of school exercises.
pub const SYSTEMS: [&[&str]; 4] = [
    &["2x - y = 1", "x + y = 2"],
    &["x + 2y = 5", "3x - y = 1"],
    &["x + y + z = 6", "x - y = 0", "2x + z = 5"],
    &["a + b = 3", "a - b = 1", "2a + c = 4"],
];

/// Parametric systems of three rows: a descender in a variable, a row
/// with a fraction (last or in the middle), in the order the rows are read.
pub const PARAMETRIC: [&[&str]; 3] = [
    &["y(t) = 3 - t", "x(t) = 3t", "z(t) = \\frac{2t - 1}{3}"],
    &["x(t) = 3t", "y(t) = 3 - t", "z(t) = \\frac{2t - 1}{3}"],
    &["x(t) = 3t", "z(t) = \\frac{2t - 1}{3}", "y(t) = 3 - t"],
];

/// Single equations whose first symbol is tall.
pub const TALL: [&str; 2] = [
    "\\int_{0}^{1} x dx = \\frac{1}{2}",
    "\\sum_{k=1}^{n} k = 10",
];
