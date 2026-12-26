//! `inksynth pages`: seeded synthetic pages for page analysis, with saved
//! truth and a fixed held-out test split (issue #321).
//!
//! Each page is written by one Cursive hand, in one language, on one ruling,
//! after one page template: text lines from the text register, generated
//! formula lines and generated diagrams. Some supplementary marks (accents,
//! dots, t bars) are written after the next block, as a writer who goes
//! back to dot an earlier word. The truth comes from the engine's letter and
//! mark indices before any analysis.
//!
//! The development and test splits share no hand, no template and no page
//! seed (see [`TEST_HANDS`], [`TEST_TEMPLATES`] and [`page_seed`]), nor any
//! text line: development pages draw from the validation lines of the
//! register, test pages from its test lines.
use crate::config::Writer;
use crate::formula::{self, Grammar, Limits};
use crate::math::{formula_line, MathConfig, DEFAULT as MATH_DEFAULT};
use crate::{embedded_list, engine_commit, sha256, Result, TEXTS};
use fastrand::Rng;
use inkcommons_cursive::{
    layout_french_with_marks, Ductus, FormulaOptions, FrenchHand, FrenchStyle, MarkSchedule,
    PenPoint, Writer as Posture,
};
use inkcommons_eval::page_corpus::{
    Class, DrawingTruth, Hint, LineTruth, Mark, MathTruth, PageTruth, TRUTH_VERSION,
};
use inkcommons_eval::texts::{self, Source};
use inkcommons_recognizer::{Ink, Point, Stroke};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

const USAGE: &str = "inksynth pages --out data/generated/<name> [--seed N] [--dev N] [--test N]";

/// Version of the generator rules. Bump it when a page changes.
pub const VERSION: u32 = 1;
pub const DEFAULT_SEED: u64 = 321;
pub const DEFAULT_DEV: usize = 480;
pub const DEFAULT_TEST: usize = 240;
/// Pages per split and seed block: seeds of the two splits never overlap.
const SEED_BLOCK: u64 = 500_000;

/// Hands of the test split. Every other hand writes development pages.
pub const TEST_HANDS: [FrenchHand; 3] = [
    FrenchHand::Ronde,
    FrenchHand::Anglaise1900,
    FrenchHand::Eduscol2013B,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Block {
    /// One line of prose on the next row.
    Text,
    /// One formula on the next row, or more rows if it is tall.
    Formula,
    /// An empty row.
    Skip,
    /// A diagram over two rows, in the flow of the page.
    Diagram,
    /// A diagram right of the first three rows, drawn last.
    Aside,
}
use Block::{Aside, Diagram, Formula, Skip, Text};

pub struct Template {
    pub id: &'static str,
    blocks: &'static [Block],
    /// Probability that a mark is written after the next block.
    delay: f64,
}

pub const TEMPLATES: [Template; 8] = [
    Template {
        id: "notes",
        blocks: &[Text, Text, Text, Text, Text],
        delay: 0.5,
    },
    Template {
        id: "skipped-rows",
        blocks: &[Text, Skip, Text, Text, Skip, Text],
        delay: 0.5,
    },
    Template {
        id: "formula-between",
        blocks: &[Text, Text, Formula, Text],
        delay: 0.4,
    },
    Template {
        id: "two-formulas",
        blocks: &[Formula, Text, Formula, Text],
        delay: 0.4,
    },
    Template {
        id: "diagram-between",
        blocks: &[Text, Diagram, Text, Text],
        delay: 0.4,
    },
    Template {
        id: "diagram-aside",
        blocks: &[Text, Text, Text, Aside],
        delay: 0.4,
    },
    Template {
        id: "worksheet",
        blocks: &[Text, Formula, Text, Diagram, Text],
        delay: 0.5,
    },
    Template {
        id: "report",
        blocks: &[Text, Text, Skip, Text, Formula, Aside],
        delay: 0.5,
    },
];

/// Templates of the test split. Every other template is for development.
pub const TEST_TEMPLATES: [&str; 2] = ["worksheet", "report"];

/// Rulings: `plain` paper (no hint, wandering baselines), or a ruling of the
/// notebook catalogue with the distance between written baselines in body
/// (x) heights.
pub const RULINGS: [(&str, Option<f64>); 4] = [
    ("plain", None),
    ("us-college-ruled", Some(3.1)),
    ("fr-seyes-2", Some(4.0)),
    ("fr-petits-carreaux-5", Some(3.33)),
];

const LANGUAGES: [&str; 2] = ["fr", "en"];
const SPLITS: [&str; 2] = ["dev", "test"];
/// Register split of the text lines of each page split.
const TEXT_POOLS: [&str; 2] = ["valid", "test"];
/// Longest text line, in characters.
const MAX_CHARS: usize = 40;

/// Seed of page `index` of split `split` (0 dev, 1 test).
pub fn page_seed(seed: u64, split: usize, index: usize) -> u64 {
    assert!((index as u64) < SEED_BLOCK, "too many pages per split");
    seed.wrapping_mul(2 * SEED_BLOCK) + split as u64 * SEED_BLOCK + index as u64
}

fn split_hands(split: usize) -> Vec<FrenchHand> {
    FrenchHand::ALL
        .into_iter()
        .filter(|h| TEST_HANDS.contains(h) == (split == 1))
        .collect()
}

fn split_templates(split: usize) -> Vec<&'static Template> {
    TEMPLATES
        .iter()
        .filter(|t| TEST_TEMPLATES.contains(&t.id) == (split == 1))
        .collect()
}

/// Ink and truth under construction.
#[derive(Default)]
struct Builder {
    ink: Ink,
    classes: Vec<Class>,
    written: Vec<String>,
    clock: f64,
}

impl Builder {
    /// Append a stroke `gap` ms after the previous one, keeping its own timing.
    fn push(&mut self, mut points: Vec<Point>, class: Class, written: String, gap: f64) -> u32 {
        let start = f64::from(points[0].t.unwrap_or(0.));
        let base = self.clock + gap.max(10.);
        for p in &mut points {
            let t = p.t.map_or(start, f64::from);
            p.t = Some((base + (t - start)) as f32);
        }
        self.clock = points.last().and_then(|p| p.t).map_or(base, f64::from);
        self.ink.strokes.push(Stroke { points });
        self.classes.push(class);
        self.written.push(written);
        (self.ink.strokes.len() - 1) as u32
    }
}

/// Placement of engine points on the page: scale about the engine origin,
/// put the engine baseline on `baseline` at `left`, then tilt by `slope`.
#[derive(Clone, Copy)]
struct Place {
    left: f64,
    baseline: f64,
    engine_baseline: f64,
    slope: f64,
}

impl Place {
    fn point(&self, p: &PenPoint, min_x: f64) -> Point {
        let x = self.left + (p.x - min_x);
        let y = self.baseline + (p.y - self.engine_baseline) + self.slope * x;
        Point {
            x: x as f32,
            y: y as f32,
            t: Some(p.time_ms as f32),
            pressure: Some(p.pressure as f32),
        }
    }
}

/// Pen-down runs of engine points: a point with the pen up starts a stroke.
fn runs(points: &[PenPoint]) -> Vec<&[PenPoint]> {
    points.chunk_by(|_, q| q.pen_down != 0).collect()
}

struct Page<'a> {
    rng: Rng,
    hand: FrenchHand,
    pen: inkcommons_cursive::CursiveOptions,
    body: f64,
    pool: &'a [String],
    builder: Builder,
    lines: Vec<LineTruth>,
    math: Vec<MathTruth>,
    drawings: Vec<DrawingTruth>,
    marks: Vec<Mark>,
    /// Delayed marks waiting for the end of the next block: word line,
    /// word, host stroke and points.
    pending: Vec<(usize, usize, u32, String, Vec<Point>)>,
    texts: Vec<String>,
    formulas: Vec<String>,
}

impl Page<'_> {
    fn flush_marks(&mut self) {
        for (line, word, host, written, points) in std::mem::take(&mut self.pending) {
            let gap = 150. + 300. * self.rng.f64();
            let id = self.builder.push(points, Class::Text, written, gap);
            self.lines[line].words[word].push(id);
            self.marks.push(Mark {
                mark: id,
                host,
                delayed: true,
            });
        }
    }

    /// Lay out a register line with marks, retrying on engine errors.
    fn text(&mut self, place: Place, delay: f64) -> Result<f64> {
        for _ in 0..32 {
            let text = &self.pool[self.rng.usize(..self.pool.len())];
            let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if text.chars().count() > MAX_CHARS || text.is_empty() {
                continue;
            }
            let seed = self.rng.u64(..);
            let Ok(gesture) = layout_french_with_marks(
                &text,
                seed,
                &self.pen,
                &FrenchStyle::default(),
                self.hand,
                &Posture::default(),
                MarkSchedule::default(),
            ) else {
                continue;
            };
            let letters: Vec<char> = text.chars().collect();
            let min_x = gesture.points.iter().map(|p| p.x).fold(f64::MAX, f64::min);
            let line = self.lines.len();
            self.lines.push(LineTruth {
                text: text.clone(),
                words: vec![Vec::new(); text.split(' ').count()],
            });
            let mut hosts: Vec<Option<u32>> = vec![None; letters.len()];
            let (mut start, mut last_end) = (0, None::<f64>);
            let mut right = place.left;
            for samples in runs(&gesture.points) {
                let letter = samples[0].letter as usize;
                let word = letters[..letter].iter().filter(|&&c| c == ' ').count();
                let points: Vec<Point> = samples.iter().map(|p| place.point(p, min_x)).collect();
                right = right.max(points.iter().map(|p| p.x as f64).fold(f64::MIN, f64::max));
                let mut written: Vec<usize> = samples.iter().map(|p| p.letter as usize).collect();
                written.dedup();
                let written: String = written.into_iter().map(|i| letters[i]).collect();
                let is_mark = gesture.marks.iter().any(|m| m.range.start == start);
                start += samples.len();
                if is_mark {
                    let host = hosts[letter].ok_or("a mark before its letter")?;
                    if self.rng.f64() < delay {
                        self.pending.push((line, word, host, written, points));
                        continue;
                    }
                    let gap = last_end.map_or(40., |e| samples[0].time_ms - e);
                    last_end = Some(samples.last().unwrap().time_ms);
                    let id = self.builder.push(points, Class::Text, written, gap);
                    self.lines[line].words[word].push(id);
                    self.marks.push(Mark {
                        mark: id,
                        host,
                        delayed: false,
                    });
                    continue;
                }
                let gap = last_end.map_or(40., |e| samples[0].time_ms - e);
                last_end = Some(samples.last().unwrap().time_ms);
                let id = self.builder.push(points, Class::Text, written, gap);
                self.lines[line].words[word].push(id);
                for p in samples {
                    hosts[p.letter as usize].get_or_insert(id);
                }
            }
            if self.lines[line].words.iter().any(Vec::is_empty) {
                return Err(format!("{text:?}: a word without ink").into());
            }
            self.texts.push(text);
            return Ok(right);
        }
        Err("no text line could be laid out".into())
    }

    /// Lay out one generated formula on the row of `baseline`, lower when it
    /// is tall. Return the bottom of the formula.
    fn formula(&mut self, left: f64, baseline: f64, slope: f64) -> Result<f64> {
        let limits = Limits {
            max_depth: 3,
            max_symbols: 24,
        };
        for _ in 0..32 {
            let page = formula::sample(&mut self.rng, limits, None, Grammar::One);
            let row = &page.lines[self.rng.usize(..page.lines.len())];
            let options = FormulaOptions {
                pen: self.pen,
                hand: self.hand,
                ductus: Ductus::Seeded,
                script_scale: 0.6 + 0.2 * self.rng.f64(),
                ornate_capitals: false,
                joined_t: 0.,
            };
            let Ok((points, latex)) = formula_line(row, self.rng.u64(..), &options) else {
                continue;
            };
            let (min_x, min_y, max_y) =
                points.iter().fold((f64::MAX, f64::MAX, f64::MIN), |a, p| {
                    (a.0.min(p.x), a.1.min(p.y), a.2.max(p.y))
                });
            let h = max_y - min_y;
            let centre = baseline - 0.5 * self.body + (h / 2. - 1.5 * self.body).max(0.);
            let place = Place {
                left,
                baseline: centre,
                engine_baseline: (min_y + max_y) / 2.,
                slope,
            };
            let mut strokes = Vec::new();
            let mut last_end = None::<f64>;
            for (k, p) in points.iter().enumerate() {
                if p.pen_down == 0 || k == 0 {
                    strokes.push(Vec::new());
                }
                strokes.last_mut().unwrap().push(p);
            }
            let mut ids = Vec::new();
            for run in strokes {
                let pts: Vec<Point> = run.iter().map(|p| place.point(p, min_x)).collect();
                let gap = last_end.map_or(40., |e| run[0].time_ms - e);
                last_end = Some(run.last().unwrap().time_ms);
                ids.push(self.builder.push(pts, Class::Maths, "maths".into(), gap));
            }
            self.math.push(MathTruth {
                latex: latex.clone(),
                strokes: ids,
            });
            self.formulas.push(latex);
            return Ok(centre + h / 2.);
        }
        Err("no formula could be laid out".into())
    }

    /// A generated diagram in the box `[x0, x1] x [y0, y1]`, y down.
    fn diagram(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, slope: f64) {
        let kinds = ["box-arrow-circle", "axes-curve", "triangle", "table"];
        let kind = kinds[self.rng.usize(..kinds.len())];
        let (w, h) = (x1 - x0, y1 - y0);
        let at = |u: f64, v: f64| (x0 + u * w, y0 + v * h);
        let mut paths: Vec<Vec<(f64, f64)>> = Vec::new();
        let rect = |a: (f64, f64), b: (f64, f64)| vec![a, (b.0, a.1), b, (a.0, b.1), a];
        match kind {
            "box-arrow-circle" => {
                paths.push(rect(at(0., 0.2), at(0.35, 0.8)));
                paths.push(vec![at(0.4, 0.5), at(0.62, 0.5)]);
                paths.push(vec![at(0.57, 0.42), at(0.63, 0.5), at(0.57, 0.58)]);
                let (cx, cy) = at(0.82, 0.5);
                let r = (0.17 * w).min(0.4 * h);
                paths.push(
                    (0..=48)
                        .map(|k| {
                            let a = std::f64::consts::TAU * k as f64 / 48. - 1.2;
                            (cx + r * a.cos(), cy + r * a.sin())
                        })
                        .collect(),
                );
            }
            "axes-curve" => {
                paths.push(vec![at(0.05, 0.9), at(1., 0.9)]);
                paths.push(vec![at(0.1, 0.95), at(0.1, 0.)]);
                let phase = self.rng.f64();
                paths.push(
                    (0..=40)
                        .map(|k| {
                            let u = 0.12 + 0.85 * k as f64 / 40.;
                            let v = 0.5 - 0.35 * (std::f64::consts::TAU * (u + phase)).sin();
                            at(u, v)
                        })
                        .collect(),
                );
            }
            "triangle" => {
                let top = 0.2 + 0.6 * self.rng.f64();
                paths.push(vec![at(0., 1.), at(1., 1.), at(top, 0.), at(0., 1.)]);
                paths.push(vec![at(top, 0.), at(top, 1.)]);
            }
            _ => {
                paths.push(rect(at(0., 0.), at(1., 1.)));
                paths.push(vec![at(0., 0.5), at(1., 0.5)]);
                paths.push(vec![at(0.33, 0.), at(0.33, 1.)]);
                paths.push(vec![at(0.66, 0.), at(0.66, 1.)]);
            }
        }
        let step = 0.06 * self.body;
        let mut ids = Vec::new();
        for path in paths {
            let mut points = Vec::new();
            let mut t = 0.;
            for pair in path.windows(2) {
                let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
                let n = (((bx - ax).hypot(by - ay) / step).ceil() as usize).max(1);
                for k in 0..n {
                    let f = k as f64 / n as f64;
                    let wobble = 0.015 * self.body;
                    let x = ax + f * (bx - ax) + wobble * (self.rng.f64() - 0.5);
                    let y = ay + f * (by - ay) + wobble * (self.rng.f64() - 0.5) + slope * x;
                    points.push(Point {
                        x: x as f32,
                        y: y as f32,
                        t: Some(t),
                        pressure: Some(0.5 + 0.1 * self.rng.f32()),
                    });
                    t += 8.;
                }
            }
            let &(x, y) = path.last().unwrap();
            points.push(Point {
                x: x as f32,
                y: (y + slope * x) as f32,
                t: Some(t),
                pressure: Some(0.4),
            });
            let gap = 120. + 200. * self.rng.f64();
            ids.push(self.builder.push(points, Class::Drawing, kind.into(), gap));
        }
        self.drawings.push(DrawingTruth {
            kind: kind.into(),
            strokes: ids,
        });
    }
}

/// Body height and baseline of a hand and pen, from the engine's own `nu`.
fn calibrate(hand: FrenchHand, pen: &inkcommons_cursive::CursiveOptions) -> Result<(f64, f64)> {
    let g = layout_french_with_marks(
        "nu",
        0,
        pen,
        &FrenchStyle::default(),
        hand,
        &Posture::default(),
        MarkSchedule::default(),
    )
    .map_err(|e| format!("calibration: {e:?}"))?;
    let (lo, hi) = g
        .points
        .iter()
        .filter(|p| p.pen_down != 0)
        .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.y), a.1.max(p.y)));
    Ok((hi - lo, hi))
}

pub struct Generated {
    pub truth: PageTruth,
    pub inkml: String,
    pub texts: Vec<String>,
    pub formulas: Vec<String>,
}

/// One page. Everything is drawn from `page_seed` and the stratum.
pub fn page(
    split: usize,
    index: usize,
    seed: u64,
    writers: &Writer<[f64; 2]>,
    pools: &[Vec<String>; 2],
) -> Result<Generated> {
    let seed = page_seed(seed, split, index);
    let mut rng = Rng::with_seed(seed);
    let language = index % 2;
    let (ruling, pitch) = RULINGS[(index / 2) % RULINGS.len()];
    let templates = split_templates(split);
    let template = templates[(index / (2 * RULINGS.len())) % templates.len()];
    let hands = split_hands(split);
    let hand = hands[rng.usize(..hands.len())];
    let writer = writers.draw(rng.u64(..));
    let pen = writer.pen(hand);
    let (body, engine_baseline) = calibrate(hand, &pen)?;
    // A larger writer fills more of each ruled row.
    let pitch_b = pitch.map(|p| p / writer.size);
    let slope = 0.03 * (2. * rng.f64() - 1.);
    let top = 3. * body;
    let hint = pitch_b.map(|p| Hint {
        origin: [0., top as f32],
        slope: slope as f32,
        spacing: (p * body) as f32,
    });
    let mut page = Page {
        rng,
        hand,
        pen,
        body,
        pool: &pools[language],
        builder: Builder::default(),
        lines: Vec::new(),
        math: Vec::new(),
        drawings: Vec::new(),
        marks: Vec::new(),
        pending: Vec::new(),
        texts: Vec::new(),
        formulas: Vec::new(),
    };
    let margin = (0.5 + 1.5 * page.rng.f64()) * body;
    let mut row_y = top;
    let mut rows = Vec::new();
    let mut right = margin;
    let advance = |page: &mut Page, row_y: &mut f64, rows: &mut Vec<f64>| {
        rows.push(*row_y);
        *row_y += match pitch_b {
            Some(p) => p * body,
            None => (3.2 + 1.2 * page.rng.f64()) * body,
        };
    };
    let mut aside = false;
    for &block in template.blocks {
        let y = row_y;
        match block {
            Text => {
                let indent = if page.rng.f64() < 0.3 {
                    1.5 * body * page.rng.f64()
                } else {
                    0.
                };
                let off = 0.15 * body * (2. * page.rng.f64() - 1.);
                let drift = if pitch.is_none() {
                    0.02 * (2. * page.rng.f64() - 1.)
                } else {
                    0.
                };
                let place = Place {
                    left: margin + indent,
                    baseline: y + off - drift * (margin + indent),
                    engine_baseline,
                    slope: slope + drift,
                };
                let delay = template.delay;
                let pending = std::mem::take(&mut page.pending);
                page.builder.clock += 400. + 1100. * page.rng.f64();
                right = right.max(page.text(place, delay)?);
                // Marks of the line above are written after this line.
                let newer = std::mem::replace(&mut page.pending, pending);
                page.flush_marks();
                page.pending = newer;
                advance(&mut page, &mut row_y, &mut rows);
            }
            Formula => {
                page.builder.clock += 400. + 1100. * page.rng.f64();
                let pending = std::mem::take(&mut page.pending);
                let left = margin + body * page.rng.f64();
                let bottom = page.formula(left, y, slope)?;
                page.pending = pending;
                page.flush_marks();
                advance(&mut page, &mut row_y, &mut rows);
                // A tall formula takes the rows it covers.
                while row_y - 1.2 * body < bottom {
                    advance(&mut page, &mut row_y, &mut rows);
                }
            }
            Skip => advance(&mut page, &mut row_y, &mut rows),
            Diagram => {
                page.builder.clock += 600. + 1200. * page.rng.f64();
                let pending = std::mem::take(&mut page.pending);
                advance(&mut page, &mut row_y, &mut rows);
                let x0 = margin + 2. * body * page.rng.f64();
                let w = (6. + 6. * page.rng.f64()) * body;
                page.diagram(x0, y - 1.2 * body, x0 + w, row_y + 0.2 * body, slope);
                page.pending = pending;
                page.flush_marks();
                advance(&mut page, &mut row_y, &mut rows);
            }
            Aside => aside = true,
        }
    }
    page.flush_marks();
    if aside {
        page.builder.clock += 800. + 1200. * page.rng.f64();
        let x0 = right + (2. + 2. * page.rng.f64()) * body;
        let w = (5. + 4. * page.rng.f64()) * body;
        let y0 = rows[0] - 2. * body;
        let y1 = rows[2.min(rows.len() - 1)];
        page.diagram(x0, y0, x0 + w, y1, slope);
    }
    let id = format!("{}-{index:05}", SPLITS[split]);
    let truth = PageTruth {
        version: TRUTH_VERSION,
        id: id.clone(),
        split: SPLITS[split].into(),
        seed,
        hand: hand.name().into(),
        template: template.id.into(),
        language: LANGUAGES[language].into(),
        ruling: ruling.into(),
        hint,
        lines: page.lines,
        drawings: page.drawings,
        math: page.math,
        marks: page.marks,
        classes: page.builder.classes,
        written: page.builder.written,
    };
    truth.validate()?;
    let source = json!({
        "generator": "inksynth pages", "version": VERSION, "id": id, "seed": seed,
        "hand": truth.hand, "template": truth.template, "language": truth.language,
        "ruling": truth.ruling, "synthetic": true,
    });
    let inkml = inkcommons_inkml::write(&page.builder.ink, &[("source", &source.to_string())]);
    Ok(Generated {
        truth,
        inkml,
        texts: page.texts,
        formulas: page.formulas,
    })
}

/// Text lines of the register per language: validation lines for
/// development pages, test lines for test pages.
fn pools(register: &[Source], split: usize) -> Result<[Vec<String>; 2]> {
    let pool = |language: &str| -> Result<Vec<String>> {
        let s = register
            .iter()
            .find(|s| s.id == format!("inkcommons-{language}"))
            .ok_or("missing register source")?;
        let lines = s.splits()[split + 1].1.lines.clone();
        Ok(lines
            .into_iter()
            .filter(|l| l.chars().count() <= MAX_CHARS)
            .collect())
    };
    Ok([pool("fr")?, pool("en")?])
}

pub fn main(mut args: impl Iterator<Item = String>) -> Result<()> {
    let (mut out, mut seed) = (None, DEFAULT_SEED);
    let (mut dev, mut test) = (DEFAULT_DEV, DEFAULT_TEST);
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(USAGE);
        match flag.as_str() {
            "--out" => out = Some(PathBuf::from(value()?)),
            "--seed" => seed = value()?.parse()?,
            "--dev" => dev = value()?.parse()?,
            "--test" => test = value()?.parse()?,
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => return Err(USAGE.into()),
        }
    }
    let out = out.ok_or(USAGE)?;
    let counts = generate(&out, seed, [dev, test])?;
    println!(
        "{} dev and {} test pages in {}",
        counts[0],
        counts[1],
        out.display()
    );
    Ok(())
}

/// Write both splits and the manifest into the new directory `out`.
pub fn generate(out: &Path, seed: u64, counts: [usize; 2]) -> Result<[usize; 2]> {
    if counts.iter().any(|&n| n == 0 || n as u64 >= SEED_BLOCK) {
        return Err("page counts must be positive and below 500000".into());
    }
    let cfg: MathConfig = toml::from_str(MATH_DEFAULT)?;
    let register = texts::check_with(TEXTS, embedded_list)
        .map_err(|e| e.join("\n"))?
        .source;
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut splits = serde_json::Map::new();
    for (split, &count) in counts.iter().enumerate() {
        let name = SPLITS[split];
        fs::create_dir(out.join(name))?;
        let pools = pools(&register, split)?;
        let mut index = String::new();
        let (mut strokes, mut marks, mut delayed) = (0, 0, 0);
        for i in 0..count {
            let g = page(split, i, seed, &cfg.writer, &pools)?;
            let t = &g.truth;
            let truth = serde_json::to_string_pretty(t)? + "\n";
            let (ink_path, truth_path) = (
                format!("{name}/{}.inkml", t.id),
                format!("{name}/{}.truth.json", t.id),
            );
            fs::write(out.join(&ink_path), &g.inkml)?;
            fs::write(out.join(&truth_path), &truth)?;
            strokes += t.classes.len();
            marks += t.marks.len();
            delayed += t.marks.iter().filter(|m| m.delayed).count();
            let row = json!({
                "id": t.id, "inkml": ink_path, "truth": truth_path, "seed": t.seed,
                "hand": t.hand, "template": t.template, "language": t.language,
                "ruling": t.ruling, "strokes": t.classes.len(),
                "inkml_sha256": sha256(&g.inkml), "truth_sha256": sha256(&truth),
                "texts": g.texts, "formulas": g.formulas,
            });
            index.push_str(&row.to_string());
            index.push('\n');
        }
        fs::write(out.join(name).join("index.jsonl"), &index)?;
        let seeds = [page_seed(seed, split, 0), page_seed(seed, split, count - 1)];
        splits.insert(
            name.into(),
            json!({
                "pages": count, "strokes": strokes, "marks": marks, "delayed_marks": delayed,
                "hands": split_hands(split).iter().map(|h| h.name()).collect::<Vec<_>>(),
                "templates": split_templates(split).iter().map(|t| t.id).collect::<Vec<_>>(),
                "seeds": seeds, "text_pool": TEXT_POOLS[split],
                "index_sha256": sha256(&index),
            }),
        );
    }
    let templates: Vec<_> = TEMPLATES
        .iter()
        .map(|t| json!({"id": t.id, "blocks": t.blocks.iter().map(|b| format!("{b:?}")).collect::<Vec<_>>(), "delay": t.delay}))
        .collect();
    let rulings: Vec<_> = RULINGS
        .iter()
        .map(|(id, pitch)| json!({"id": id, "pitch_body_heights": pitch}))
        .collect();
    let manifest = json!({
        "version": 1, "kind": "pages", "synthetic": true, "generator": "inksynth pages",
        "generator_version": VERSION, "crate_version": env!("CARGO_PKG_VERSION"),
        "engine_commit": engine_commit()?, "truth_version": TRUTH_VERSION,
        "seed": seed, "counts": {"dev": counts[0], "test": counts[1]},
        "inputs": {
            "texts_sha256": sha256(TEXTS), "math_config_sha256": sha256(MATH_DEFAULT),
            "grammar": Grammar::One.name(), "formula_limits": {"max_depth": 3, "max_symbols": 24},
            "writer_bounds": cfg.writer, "max_chars": MAX_CHARS,
        },
        "parameters": {"templates": templates, "rulings": rulings, "languages": LANGUAGES,
            "strata": "page i: language i mod 2, ruling (i div 2) mod 4, template (i div 8) mod templates of the split; hand drawn from the page seed among the hands of the split"},
        "split_rule": format!(
            "Test pages use only the hands {:?} and the templates {:?}; development pages use every other hand and template. Page seed = seed * {} + split * {} + index (split 0 dev, 1 test), so seeds of the two splits never overlap. Development text lines come from the validation lines of data/texts.toml, test lines from its test lines. The test split is fixed: same seed, counts, engine commit and generator version give the same index_sha256.",
            TEST_HANDS.iter().map(|h| h.name()).collect::<Vec<_>>(), TEST_TEMPLATES, 2 * SEED_BLOCK, SEED_BLOCK),
        "splits": splits,
        "sources": [
            {"id": "inkcommons-cursive", "licence": "MIT", "note": "Synthetic ink drawn by the engine at engine_commit. No real handwriting."},
            {"id": "data/texts.toml", "note": "Text lines of the inkcommons-fr and inkcommons-en register sources"},
            {"id": "inksynth-math-grammar", "licence": "MIT", "note": "Formulas from crates/synth/src/formula.rs"},
        ],
    });
    fs::write(
        out.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)? + "\n",
    )?;
    fs::write(out.join("LICENSE"), include_str!("../../../LICENSE"))?;
    Ok(counts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn tmp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("inksynth-pages-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn splits_are_disjoint_by_hand_template_and_seed() {
        let hands: Vec<BTreeSet<_>> = (0..2)
            .map(|s| split_hands(s).into_iter().map(|h| h.name()).collect())
            .collect();
        assert!(hands[0].is_disjoint(&hands[1]));
        assert_eq!(hands[0].len() + hands[1].len(), FrenchHand::ALL.len());
        let templates: Vec<BTreeSet<_>> = (0..2)
            .map(|s| split_templates(s).into_iter().map(|t| t.id).collect())
            .collect();
        assert!(templates[0].is_disjoint(&templates[1]));
        assert_eq!(templates[1].len(), TEST_TEMPLATES.len());
        assert!(
            page_seed(DEFAULT_SEED, 0, SEED_BLOCK as usize - 1) < page_seed(DEFAULT_SEED, 1, 0)
        );
        assert!(
            page_seed(DEFAULT_SEED, 1, SEED_BLOCK as usize - 1) < page_seed(DEFAULT_SEED + 1, 0, 0)
        );
        for (id, _) in RULINGS.iter().skip(1) {
            assert!(inkcommons_eval::rulings::ids().contains(*id), "{id}");
        }
    }

    #[test]
    fn pages_are_deterministic_valid_and_cover_every_block() {
        let (a, b) = (tmp("a"), tmp("b"));
        generate(&a, 7, [16, 8]).unwrap();
        generate(&b, 7, [16, 8]).unwrap();
        for split in SPLITS {
            let index = fs::read_to_string(a.join(split).join("index.jsonl")).unwrap();
            assert_eq!(
                index,
                fs::read_to_string(b.join(split).join("index.jsonl")).unwrap()
            );
            for row in index.lines() {
                let row: serde_json::Value = serde_json::from_str(row).unwrap();
                let truth = fs::read_to_string(a.join(row["truth"].as_str().unwrap())).unwrap();
                let truth: PageTruth = serde_json::from_str(&truth).unwrap();
                truth.validate().unwrap();
                let doc = inkcommons_inkml::read(
                    &fs::read_to_string(a.join(row["inkml"].as_str().unwrap())).unwrap(),
                )
                .unwrap();
                assert_eq!(doc.ink.strokes.len(), truth.classes.len());
                assert_eq!(truth.hint.is_none(), truth.ruling == "plain");
            }
        }
        let manifest: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(a.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest["synthetic"], true);
        let all: Vec<PageTruth> = SPLITS
            .iter()
            .flat_map(|s| {
                let dir = a.join(s);
                fs::read_dir(&dir)
                    .unwrap()
                    .filter_map(|e| {
                        let p = e.unwrap().path();
                        p.to_str()
                            .unwrap()
                            .ends_with(".truth.json")
                            .then(|| serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap())
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        assert!(all.iter().any(|t| !t.math.is_empty()));
        assert!(all.iter().any(|t| !t.drawings.is_empty()));
        assert!(all.iter().any(|t| t.marks.iter().any(|m| m.delayed)));
        let languages: BTreeSet<_> = all.iter().map(|t| t.language.as_str()).collect();
        let rulings: BTreeSet<_> = all.iter().map(|t| t.ruling.as_str()).collect();
        assert_eq!(languages.len(), 2);
        assert_eq!(rulings.len(), RULINGS.len());
        for t in &all {
            let test = t.split == "test";
            assert_eq!(TEST_TEMPLATES.contains(&t.template.as_str()), test);
            assert_eq!(TEST_HANDS.iter().any(|h| h.name() == t.hand), test);
        }
        assert!(
            generate(&a, 7, [1, 1]).is_err(),
            "never writes into an existing directory"
        );
        fs::remove_dir_all(a).unwrap();
        fs::remove_dir_all(b).unwrap();
    }
}
