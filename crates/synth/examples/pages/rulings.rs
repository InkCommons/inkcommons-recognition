//! Ruled pages for page analysis (#323): large and small squares, skipped
//! rows, margin notes, a rotated sheet, drifting lines, wrong ruling
//! metadata, and a page whose writing size changes between lines. Lines are
//! written by the MIT Cursive engine on synthetic rows. Truth comes from the
//! engine's letter indices and the construction, never from the analyser.
use inkcommons_cursive::{layout_french_with_marks, FrenchHand, FrenchStyle, MarkSchedule, Writer};
use inkcommons_recognizer::page::{analyze_page, PageLayout, PageOptions, Ruling};
use inkcommons_recognizer::{Ink, Point, Stroke};

/// Approximate x-height of both hands in engine units.
pub const X: f32 = 0.43;

const TEXTS: [&str; 6] = [
    "le chat dort sur le mur",
    "un bateau sur la mer",
    "we read a short tale",
    "la mer est calme",
    "the wind is cold today",
    "mon frère joue dehors",
];

/// One written line: its text, the ruled row of its baseline, its left edge
/// and its size, in x-heights. A negative `left` puts the right edge of the
/// line that far left of the text block: a note in the margin.
#[derive(Clone, Copy)]
pub struct Row {
    pub text: &'static str,
    pub row: f32,
    pub left: f32,
    pub scale: f32,
    /// Baseline rise per unit of width, against the ruling.
    pub drift: f32,
}

impl Row {
    fn new(text: &'static str, row: f32) -> Self {
        Self {
            text,
            row,
            left: 0.,
            scale: 1.,
            drift: 0.,
        }
    }
}

/// A ruled page with its truth.
pub struct Ruled {
    pub name: &'static str,
    pub ink: Ink,
    /// Truth lines, each a list of words, each a sorted list of ordinals.
    pub lines: Vec<Vec<Vec<u32>>>,
    /// The ruling as given to the analyser, true or wrong.
    pub ruling: Ruling,
}

/// Write `rows` at `pitch` x-heights per ruled row, then turn the sheet by
/// `angle` radians about the origin. Returns the ink, its truth and the true
/// ruling.
fn write(
    hand: FrenchHand,
    seed: u64,
    rows: &[Row],
    pitch: f32,
    angle: f32,
) -> (Ink, Vec<Vec<Vec<u32>>>, Ruling) {
    let (sin, cos) = angle.sin_cos();
    let mut ink = Ink::default();
    let mut lines = Vec::new();
    for (k, row) in rows.iter().enumerate() {
        let gesture = layout_french_with_marks(
            row.text,
            seed + k as u64,
            &hand.pen(),
            &FrenchStyle::default(),
            hand,
            &Writer::default(),
            MarkSchedule::default(),
        )
        .unwrap();
        let s = row.scale;
        let (lo, hi) = gesture
            .points
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| {
                (l.min(p.x), h.max(p.x))
            });
        let left = if row.left < 0. {
            row.left * X - (hi - lo) as f32 * s
        } else {
            row.left * X
        };
        let base = row.row * pitch * X;
        let letters: Vec<_> = row.text.chars().collect();
        let mut words = vec![Vec::new(); row.text.split_whitespace().count()];
        for samples in gesture.points.chunk_by(|_, q| q.pen_down != 0) {
            let letter = samples[0].letter as usize;
            let word = letters[..letter].iter().filter(|&&c| c == ' ').count();
            let points = samples
                .iter()
                .map(|p| {
                    let dx = (p.x - lo) as f32 * s;
                    let (x, y) = (left + dx, base + p.y as f32 * s - row.drift * dx);
                    Point {
                        x: x * cos - y * sin,
                        y: x * sin + y * cos,
                        pressure: Some(p.pressure as f32),
                        t: Some(p.time_ms as f32),
                    }
                })
                .collect();
            words[word].push(ink.strokes.len() as u32);
            ink.strokes.push(Stroke { points });
        }
        lines.push(words);
    }
    let ruling = Ruling {
        origin: [0., 0.],
        slope: angle.tan(),
        spacing: pitch * X / cos,
    };
    (ink, lines, ruling)
}

fn rows(spec: &[(usize, f32)]) -> Vec<Row> {
    spec.iter()
        .map(|&(t, row)| Row::new(TEXTS[t], row))
        .collect()
}

/// Every pattern of #323 with both hands. The true ruling is given unless
/// the pattern is wrong metadata.
pub fn all() -> Vec<Ruled> {
    let mut pages = Vec::new();
    for (h, hand) in [FrenchHand::Anglaise, FrenchHand::Connected]
        .into_iter()
        .enumerate()
    {
        let seed = 323 + 100 * h as u64;
        let mut page = |name, rows: &[Row], pitch, angle, ruling: Option<fn(Ruling) -> Ruling>| {
            let (ink, lines, truth) = write(hand, seed, rows, pitch, angle);
            let ruling = ruling.map_or(truth, |wrong| wrong(truth));
            pages.push(Ruled {
                name,
                ink,
                lines,
                ruling,
            });
        };
        // Large squares: one line on every grid line, 2.7 x-heights apart.
        page(
            "large squares",
            &rows(&[(0, 0.), (1, 1.), (2, 2.), (3, 3.), (4, 4.)]),
            2.7,
            0.,
            None,
        );
        // Small squares of 1.6 x-heights: a line every second grid line.
        page(
            "small squares",
            &rows(&[(0, 0.), (1, 2.), (2, 4.), (3, 6.), (4, 8.)]),
            1.6,
            0.,
            None,
        );
        let skipped = rows(&[(0, 0.), (1, 1.), (2, 3.), (3, 4.), (4, 6.)]);
        page("skipped rows", &skipped, 3., 0., None);
        // Short notes left of the text block on two ruled rows.
        let mut margin = rows(&[(0, 0.), (1, 1.), (2, 2.), (3, 3.)]);
        margin[2].left = 1.5;
        margin.push(Row {
            left: -10.,
            ..Row::new("vu", 1.)
        });
        margin.push(Row {
            left: -10.,
            ..Row::new("note", 3.)
        });
        page("margin", &margin, 3., 0., None);
        let plain = rows(&[(0, 0.), (1, 1.), (2, 2.), (3, 3.), (4, 4.)]);
        page("rotation", &plain, 3., 0.07, None);
        page("rotation back", &plain, 3., -0.05, None);
        // Lines that leave their ruled row: up to 0.6 x-heights at the end.
        let mut drift = plain.clone();
        for (k, row) in drift.iter_mut().enumerate() {
            row.drift = if k % 2 == 0 { 0.025 } else { -0.02 };
        }
        page("drift", &drift, 3., 0., None);
        page(
            "wrong spacing",
            &skipped,
            3.,
            0.,
            Some(|r| Ruling {
                spacing: 0.37 * r.spacing,
                ..r
            }),
        );
        page(
            "wrong origin",
            &skipped,
            3.,
            0.,
            Some(|r| Ruling {
                origin: [0., 0.5 * r.spacing],
                ..r
            }),
        );
        page(
            "wrong slope",
            &skipped,
            3.,
            0.,
            Some(|r| Ruling { slope: 0.25, ..r }),
        );
    }
    pages
}

/// Plain pages whose writing size doubles or halves from one line to the
/// next. The row pitch follows the larger of two neighbouring lines.
pub fn scales() -> Vec<(Ink, Vec<Vec<Vec<u32>>>)> {
    let mut pages = Vec::new();
    for (h, hand) in [FrenchHand::Anglaise, FrenchHand::Connected]
        .into_iter()
        .enumerate()
    {
        for sizes in [[1.; 5], [1., 2., 1., 2., 1.], [2., 1., 1., 2., 2.]] {
            let mut row = 0.;
            let mut spec = Vec::new();
            for (k, &scale) in sizes.iter().enumerate() {
                if k > 0 {
                    row += 3.2 * f32::max(sizes[k - 1], scale);
                }
                spec.push(Row {
                    scale,
                    ..Row::new(TEXTS[k], row)
                });
            }
            let (ink, lines, _) = write(hand, 600 + 10 * h as u64, &spec, 1., 0.);
            pages.push((ink, lines));
        }
    }
    pages
}

pub fn analyze(ink: &Ink, ruling: Option<Ruling>) -> PageLayout {
    analyze_page(
        ink,
        PageOptions {
            ruling,
            ..Default::default()
        },
    )
    .unwrap()
}

/// Lines and words of a layout as sorted sets, to compare with the truth.
pub fn grouping(page: &PageLayout) -> Vec<Vec<Vec<u32>>> {
    let mut lines: Vec<Vec<Vec<u32>>> = page
        .lines
        .iter()
        .map(|l| {
            let mut words: Vec<_> = l
                .words
                .iter()
                .map(|w| {
                    let mut w = w.clone();
                    w.sort_unstable();
                    w
                })
                .collect();
            words.sort();
            words
        })
        .collect();
    lines.sort();
    lines
}

pub fn truth(lines: &[Vec<Vec<u32>>]) -> Vec<Vec<Vec<u32>>> {
    let mut lines: Vec<Vec<Vec<u32>>> = lines
        .iter()
        .map(|l| {
            let mut words: Vec<_> = l.iter().filter(|w| !w.is_empty()).cloned().collect();
            words.sort();
            words
        })
        .collect();
    lines.sort();
    lines
}
