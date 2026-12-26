//! `inksynth documents`: seeded synthetic documents with exact truth for the
//! teacher filter and later training (ADR 0051, issue #388). A new corpus,
//! versioned apart from `inksynth pages`, whose generator and frozen test
//! split it leaves as they are.
//!
//! A document is written by one writer, in one language, on one ruling,
//! after one template of blocks:
//!
//! - headings, sometimes underlined;
//! - paragraphs, with inline formulas, crossed-out and underlined words;
//! - bulleted and numbered lists;
//! - displayed formulas and braced systems of equations;
//! - tables with ruled cells;
//! - diagrams, and margin notes with an arrow to the line they comment.
//!
//! Writers are Cursive school hands, or writers drawn from a population file
//! (groups of at least 5 writers, publishable only). The page layout is
//! drawn from a population layout profile with `graphometry::layout`: line
//! spacing, margins, baseline bow, word offsets and size drift. Each
//! document also draws a slant drift down the page, a pen pressure factor
//! and a sampling rate.
//!
//! Splits `train`, `valid` and `test` are disjoint by engine hand,
//! population group, template, page seed and text line (the register's
//! training lines, without held-out prompt texts, its validation lines and
//! its test lines). Formulas that are real prompts are never drawn.
use crate::config::Writer as WriterBounds;
use crate::formula::{self, Grammar, Limits};
use crate::math::{formula_line, MathConfig, DEFAULT as MATH_DEFAULT};
use crate::population::Population;
use crate::style::{self, StyledWriter};
use crate::{embedded_list, engine_commit, sha256, Result, TEXTS};
use fastrand::Rng;
use inkcommons_cursive::{
    layout_french_with_marks, layout_school_styled, CursiveOptions, Ductus, FormulaOptions,
    FrenchHand, FrenchStyle, Gesture, MarkSchedule, PenPoint, Writer as Posture,
};
use inkcommons_eval::document_corpus::{
    DocumentDrawing, DocumentLine, DocumentMath, DocumentTruth, DocumentWriter, Region,
    DOCUMENT_TRUTH_VERSION,
};
use inkcommons_eval::page_corpus::{Class, Hint, Mark};
use inkcommons_eval::texts::{self, Source};
use inkcommons_graphometry::layout::{shape_line, LayoutStyle};
use inkcommons_recognizer::{Ink, Point, Stroke};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

const USAGE: &str = "inksynth documents --out data/generated/<name> [--seed N] [--train N] [--valid N] [--test N] [--population FILE] [--page-layout FILE] [--render SPLIT,...] [--jobs N] [--source-commit SHA] [--rich-systems]";

/// Version of the generator rules. Bump it when a document changes.
pub const VERSION: u32 = 1;
pub const DEFAULT_SEED: u64 = 388;
pub const DEFAULT_COUNTS: [usize; 3] = [600, 60, 200];
const SEED_BLOCK: u64 = 1_000_000;
pub const SPLITS: [&str; 3] = ["train", "valid", "test"];
/// Register split of the text lines of each document split.
const TEXT_POOLS: [&str; 3] = ["train", "valid", "test"];

/// Engine hands of each split. Population writers start from Traditionnelle;
/// their split is their population group's.
pub const VALID_HANDS: [FrenchHand; 2] = [FrenchHand::Connected, FrenchHand::Eduscol2013A];
pub const TEST_HANDS: [FrenchHand; 3] = [
    FrenchHand::Ronde,
    FrenchHand::Anglaise1900,
    FrenchHand::Eduscol2013B,
];

/// Split of population group `g` of `groups`: the last group is test, the
/// one before it validation, every other group training.
pub fn group_split(g: usize, groups: usize) -> usize {
    (g + 3).saturating_sub(groups).min(2)
}

/// Probability that a document's writer comes from the population, when a
/// population file is given.
const POPULATION_SHARE: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Block {
    Heading,
    Paragraph(usize),
    List(usize),
    Display,
    System,
    Table,
    Diagram,
    Margin,
}
use Block::{Diagram, Display, Heading, List, Margin, Paragraph, System, Table};

pub struct Template {
    pub id: &'static str,
    split: usize,
    blocks: &'static [Block],
}

pub const TEMPLATES: [Template; 10] = [
    Template {
        id: "notes",
        split: 0,
        blocks: &[Heading, Paragraph(3), List(3), Margin],
    },
    Template {
        id: "exercise-sheet",
        split: 0,
        blocks: &[Heading, Paragraph(1), Display, Paragraph(1), System],
    },
    Template {
        id: "summary",
        split: 0,
        blocks: &[Heading, List(4), Paragraph(2)],
    },
    Template {
        id: "lab-notes",
        split: 0,
        blocks: &[Heading, Paragraph(2), Table, Paragraph(1)],
    },
    Template {
        id: "derivation",
        split: 0,
        blocks: &[Paragraph(1), Display, Paragraph(1), System, Margin],
    },
    Template {
        id: "mind-map",
        split: 0,
        blocks: &[Heading, Diagram, List(2), Margin],
    },
    Template {
        id: "lesson-plan",
        split: 1,
        blocks: &[Heading, Paragraph(2), System, List(2), Margin],
    },
    Template {
        id: "memo",
        split: 1,
        blocks: &[Heading, Paragraph(2), Table, Display],
    },
    Template {
        id: "worked-example",
        split: 2,
        blocks: &[Heading, Paragraph(1), System, Paragraph(1), Display, Margin],
    },
    Template {
        id: "report-page",
        split: 2,
        blocks: &[Heading, Paragraph(2), Table, List(2), Diagram],
    },
];

/// Rulings, as in `inksynth pages`: plain paper or a catalogue ruling with
/// the distance between written baselines in body heights.
pub const RULINGS: [(&str, Option<f64>); 4] = [
    ("plain", None),
    ("us-college-ruled", Some(3.1)),
    ("fr-seyes-2", Some(4.0)),
    ("fr-petits-carreaux-5", Some(3.33)),
];
const LANGUAGES: [&str; 2] = ["fr", "en"];
const MAX_CHARS: usize = 38;
/// Room above a baseline that the next line's ascenders and capitals need,
/// in body heights: displayed maths ends above it.
const ASCENDER: f64 = 2.7;
/// Sampling rates drawn per document, in Hz.
const RATES: [f64; 5] = [60., 90., 120., 180., 240.];

/// The default page-layout population: hand-made and synthetic, measured on
/// no writer. Values in x-heights, as in `eval/reports/teacher-pilot.md`. A
/// measured population profile replaces it with `--page-layout`.
fn default_layout() -> Value {
    let s = |mean: f64, between: f64, within: f64, n_of: &str| {
        json!({"kind": "continuous", "unit": "x_height", "n": 40, "n_of": n_of, "status": "ok",
               "within": {"mean": mean, "sd": within}, "between": {"mean": mean, "sd": between}})
    };
    json!({
        "format": "inkcommons-style-profile", "version": 1, "scope": "population",
        "layout": {
            "line": {
                "spacing": s(3.4, 0.5, 0.25, "line_pairs"),
                "margin_drift": s(0.1, 0.35, 0., "line_pairs"),
                "left_margin": s(0., 0., 0.4, "lines"),
                "baseline_bow": s(0., 0.15, 0., "lines"),
                "word_offset_sd": s(0.08, 0.04, 0., "lines"),
            },
            "size_drift": {
                "along_line": s(0., 0.008, 0., "lines"),
                "down_page": s(0., 0.05, 0., "pages"),
            },
        },
        "privacy": {"classification": "aggregate", "publishable": true},
        "note": "inksynth documents default: hand-made synthetic layout, no writer measured",
    })
}

/// Seed of document `index` of split `split`.
pub fn document_seed(seed: u64, split: usize, index: usize) -> u64 {
    assert!((index as u64) < SEED_BLOCK, "too many documents per split");
    seed.wrapping_mul(3 * SEED_BLOCK) + split as u64 * SEED_BLOCK + index as u64
}

fn split_hands(split: usize) -> Vec<FrenchHand> {
    FrenchHand::ALL
        .into_iter()
        .filter(|h| match split {
            1 => VALID_HANDS.contains(h),
            2 => TEST_HANDS.contains(h),
            _ => !VALID_HANDS.contains(h) && !TEST_HANDS.contains(h),
        })
        .collect()
}

fn split_templates(split: usize) -> Vec<&'static Template> {
    TEMPLATES.iter().filter(|t| t.split == split).collect()
}

/// A document's writer: a school hand with a drawn pen, or a population
/// writer.
enum Hand {
    Engine(FrenchHand, CursiveOptions),
    Styled(Box<StyledWriter>),
}

impl Hand {
    fn gesture(&self, text: &str, seed: u64) -> std::result::Result<Gesture, String> {
        match self {
            Hand::Engine(hand, pen) => layout_french_with_marks(
                text,
                seed,
                pen,
                &FrenchStyle::default(),
                *hand,
                &Posture::default(),
                MarkSchedule::default(),
            ),
            Hand::Styled(w) => layout_school_styled(
                text,
                seed,
                &w.pen,
                &w.french,
                &w.features,
                &w.writer,
                MarkSchedule::default(),
                &w.profile,
            ),
        }
        .map_err(|e| format!("{e:?}"))
    }

    fn formula_options(&self, rng: &mut Rng) -> FormulaOptions {
        let (hand, pen) = match self {
            Hand::Engine(h, p) => (*h, *p),
            Hand::Styled(w) => (FrenchHand::Traditionnelle, w.pen),
        };
        FormulaOptions {
            pen,
            hand,
            ductus: Ductus::Seeded,
            script_scale: 0.6 + 0.2 * rng.f64(),
            ornate_capitals: false,
            joined_t: 0.,
        }
    }
}

/// A text line written by the engine, before placement.
struct Prepared {
    text: String,
    gesture: Gesture,
    min_x: f64,
    width: f64,
}

/// Where a line goes: its left edge, baseline (y down), the engine
/// baseline, the tilt, the scale and the slant drift (a shear about the
/// baseline).
#[derive(Clone, Copy)]
struct Place {
    left: f64,
    baseline: f64,
    engine_baseline: f64,
    slope: f64,
    scale: f64,
    shear: f64,
}

impl Place {
    fn point(&self, p: &PenPoint, min_x: f64) -> Point {
        let dx = (p.x - min_x) * self.scale;
        let dy = (p.y - self.engine_baseline) * self.scale;
        let x = self.left + dx - self.shear * dy;
        Point {
            x: x as f32,
            y: (self.baseline + dy + self.slope * x) as f32,
            t: Some(p.time_ms as f32),
            pressure: Some(p.pressure as f32),
        }
    }
}

fn runs(points: &[PenPoint]) -> Vec<&[PenPoint]> {
    points.chunk_by(|_, q| q.pen_down != 0).collect()
}

/// Bounding box `[x0, y0, x1, y1]` of points.
fn bbox<'a>(points: impl IntoIterator<Item = &'a Point>) -> [f64; 4] {
    points
        .into_iter()
        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
            let (x, y) = (f64::from(p.x), f64::from(p.y));
            [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
        })
}

struct Doc<'a> {
    rng: Rng,
    /// See `Options::rich_systems`.
    rich_systems: bool,
    hand: Hand,
    body: f64,
    pool: &'a [String],
    words: &'a [String],
    layout: LayoutStyle,
    pressure: f64,
    ink: Ink,
    classes: Vec<Class>,
    kinds: Vec<String>,
    written: Vec<String>,
    clock: f64,
    regions: Vec<Region>,
    lines: Vec<DocumentLine>,
    math: Vec<DocumentMath>,
    drawings: Vec<DocumentDrawing>,
    marks: Vec<Mark>,
    /// Word boxes of each line.
    boxes: Vec<Vec<[f64; 4]>>,
    /// Baseline, slope and scale of each line: y = baseline + slope * x.
    bases: Vec<(f64, f64, f64)>,
    texts: Vec<String>,
    formulas: Vec<String>,
}

impl Doc<'_> {
    fn push(
        &mut self,
        mut points: Vec<Point>,
        class: Class,
        kind: &str,
        written: String,
        gap: f64,
    ) -> u32 {
        let start = f64::from(points[0].t.unwrap_or(0.));
        let base = self.clock + gap.max(10.);
        for p in &mut points {
            let t = p.t.map_or(start, f64::from);
            p.t = Some((base + (t - start)) as f32);
            p.pressure = p
                .pressure
                .map(|f| (f64::from(f) * self.pressure).min(1.) as f32);
        }
        self.clock = points.last().and_then(|p| p.t).map_or(base, f64::from);
        self.ink.strokes.push(Stroke { points });
        self.classes.push(class);
        self.kinds.push(kind.into());
        self.written.push(written);
        (self.ink.strokes.len() - 1) as u32
    }

    fn region(&mut self, kind: &str) -> usize {
        self.regions.push(Region {
            kind: kind.into(),
            lines: vec![],
            math: vec![],
            drawings: vec![],
        });
        self.regions.len() - 1
    }

    /// Engine ink of `text`, or None when the writer cannot write it.
    fn prepare(&mut self, text: &str) -> Option<Prepared> {
        let gesture = self.hand.gesture(text, self.rng.u64(..)).ok()?;
        let xs = gesture
            .points
            .iter()
            .filter(|p| p.pen_down != 0)
            .map(|p| p.x);
        let (lo, hi) = xs.fold((f64::MAX, f64::MIN), |a, x| (a.0.min(x), a.1.max(x)));
        (lo < hi).then(|| Prepared {
            text: text.into(),
            gesture,
            min_x: lo,
            width: hi - lo,
        })
    }

    /// A register line of at most `max` characters, written.
    fn prepare_from_pool(&mut self, max: usize, prefix: &str) -> Result<Prepared> {
        for _ in 0..64 {
            let raw = &self.pool[self.rng.usize(..self.pool.len())];
            let text: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
            if text.is_empty() || text.chars().count() > max {
                continue;
            }
            if let Some(p) = self.prepare(&format!("{prefix}{text}")) {
                return Ok(p);
            }
        }
        Err("no text line could be written".into())
    }

    /// Short words for headings, cells and notes: register words of letters.
    fn short_text(&mut self, words: usize, max: usize) -> Result<Prepared> {
        for _ in 0..64 {
            let mut text = Vec::new();
            for _ in 0..words {
                text.push(self.words[self.rng.usize(..self.words.len())].clone());
            }
            let mut text = text.join(" ");
            if text.chars().count() > max {
                continue;
            }
            // Capitalise the first letter, as a heading or a note would be.
            if let Some(c) = text.chars().next() {
                text = c.to_uppercase().collect::<String>() + &text[c.len_utf8()..];
            }
            if let Some(p) = self.prepare(&text) {
                return Ok(p);
            }
        }
        Err("no short text could be written".into())
    }

    /// Place and write a prepared line. Marks are delayed to after the line
    /// with probability `delay`. Returns the line index and its right edge.
    fn commit(
        &mut self,
        p: &Prepared,
        place: Place,
        role: &str,
        region: usize,
        delay: f64,
    ) -> Result<(usize, f64)> {
        let letters: Vec<char> = p.text.chars().collect();
        let line = self.lines.len();
        let nwords = p.text.split(' ').count();
        // Ink of the line with the character of every point, then the line
        // layout of the page (bow, word offsets, size along the line).
        let runs: Vec<&[PenPoint]> = runs(&p.gesture.points);
        let mut ink = Ink::default();
        let mut owners: Vec<Vec<u32>> = Vec::new();
        for r in &runs {
            ink.strokes.push(Stroke {
                points: r.iter().map(|q| place.point(q, p.min_x)).collect(),
            });
            owners.push(r.iter().map(|q| q.letter).collect());
        }
        let shape_seed = self.rng.u64(..);
        shape_line(
            &mut ink,
            &owners,
            &p.text,
            place.baseline + place.slope * place.left,
            self.body * place.scale,
            &self.layout,
            shape_seed,
        );
        self.bases.push((place.baseline, place.slope, place.scale));
        self.lines.push(DocumentLine {
            text: p.text.clone(),
            words: vec![Vec::new(); nwords],
            role: role.into(),
            region,
        });
        self.regions[region].lines.push(line);
        let mut boxes = vec![[f64::MAX, f64::MAX, f64::MIN, f64::MIN]; nwords];
        let mut hosts: Vec<Option<u32>> = vec![None; letters.len()];
        let mut pending = Vec::new();
        let (mut start, mut last_end) = (0, None::<f64>);
        let mut right = place.left;
        for (k, samples) in runs.iter().enumerate() {
            let letter = samples[0].letter as usize;
            let word = letters[..letter].iter().filter(|&&c| c == ' ').count();
            let points = std::mem::take(&mut ink.strokes[k].points);
            let b = bbox(&points);
            right = right.max(b[2]);
            let w = &mut boxes[word];
            *w = [
                w[0].min(b[0]),
                w[1].min(b[1]),
                w[2].max(b[2]),
                w[3].max(b[3]),
            ];
            let mut chars: Vec<usize> = samples.iter().map(|q| q.letter as usize).collect();
            chars.dedup();
            let written: String = chars.into_iter().map(|i| letters[i]).collect();
            let is_mark = p.gesture.marks.iter().any(|m| m.range.start == start);
            start += samples.len();
            if is_mark {
                let host = hosts[letter].ok_or("a mark before its letter")?;
                if self.rng.f64() < delay {
                    pending.push((word, host, written, points));
                    continue;
                }
                let gap = last_end.map_or(40., |e| samples[0].time_ms - e);
                last_end = Some(samples.last().unwrap().time_ms);
                let id = self.push(points, Class::Text, "mark", written, gap);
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
            let id = self.push(points, Class::Text, "letter", written, gap);
            self.lines[line].words[word].push(id);
            for q in *samples {
                hosts[q.letter as usize].get_or_insert(id);
            }
        }
        for (word, host, written, points) in pending {
            let gap = 150. + 300. * self.rng.f64();
            let id = self.push(points, Class::Text, "mark", written, gap);
            self.lines[line].words[word].push(id);
            self.marks.push(Mark {
                mark: id,
                host,
                delayed: true,
            });
        }
        if self.lines[line].words.iter().any(Vec::is_empty) {
            return Err(format!("{:?}: a word without ink", p.text).into());
        }
        self.boxes.push(boxes);
        self.texts.push(p.text.clone());
        Ok((line, right))
    }

    /// A hand-drawn polyline through `path`, with a little wobble.
    fn polyline(&mut self, path: &[(f64, f64)], kind: &str, class: Class, gap: f64) -> u32 {
        let step = 0.06 * self.body;
        let (mut points, mut t) = (Vec::new(), 0f32);
        for pair in path.windows(2) {
            let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
            let n = (((bx - ax).hypot(by - ay) / step).ceil() as usize).max(1);
            for k in 0..n {
                let f = k as f64 / n as f64;
                let wobble = 0.015 * self.body;
                points.push(Point {
                    x: (ax + f * (bx - ax) + wobble * (self.rng.f64() - 0.5)) as f32,
                    y: (ay + f * (by - ay) + wobble * (self.rng.f64() - 0.5)) as f32,
                    t: Some(t),
                    pressure: Some(0.5 + 0.1 * self.rng.f32()),
                });
                t += 8.;
            }
        }
        let &(x, y) = path.last().unwrap();
        points.push(Point {
            x: x as f32,
            y: y as f32,
            t: Some(t),
            pressure: Some(0.4),
        });
        self.push(points, class, kind, kind.into(), gap)
    }

    /// An underline or a crossing-out of words `[w0, w1]` of `line`.
    fn markup(&mut self, kind: &str, line: usize, w0: usize, w1: usize, region: usize) {
        let b = self.boxes[line][w0..=w1].iter().fold(
            [f64::MAX, f64::MAX, f64::MIN, f64::MIN],
            |a, b| {
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]
            },
        );
        let (x0, x1) = (b[0] - 0.15 * self.body, b[2] + 0.15 * self.body);
        // The line's own baseline under the words: descenders do not lift
        // a crossing-out.
        let (baseline, slope, scale) = self.bases[line];
        let (base, body) = (baseline + slope * (x0 + x1) / 2., self.body * scale);
        let path: Vec<(f64, f64)> = if kind == "underline" {
            let y = b[3] + 0.25 * self.body;
            vec![(x0, y + 0.05 * self.body * (self.rng.f64() - 0.5)), (x1, y)]
        } else if self.rng.f64() < 0.6 {
            // A stroke through the middle of the x-height.
            let y = base - 0.55 * body;
            vec![(x0, y), (x1, y - 0.1 * body)]
        } else {
            // A tight zigzag over the word.
            let (top, bottom) = (base - 1.15 * body, base + 0.05 * body);
            let n = (((x1 - x0) / (0.35 * self.body)).ceil() as usize).max(2);
            (0..=n)
                .map(|k| {
                    (
                        x0 + (x1 - x0) * k as f64 / n as f64,
                        if k % 2 == 0 { bottom } else { top },
                    )
                })
                .collect()
        };
        let gap = 200. + 300. * self.rng.f64();
        let id = self.polyline(&path, kind, Class::Drawing, gap);
        let d = self.drawings.len();
        self.drawings.push(DocumentDrawing {
            kind: kind.into(),
            strokes: vec![id],
            targets: (w0..=w1).map(|w| [line, w]).collect(),
            region,
        });
        self.regions[region].drawings.push(d);
    }

    /// Write a formula's engine points at `left`, centred on `centre`
    /// (y down). Returns the strokes and the bottom.
    fn formula_ink(
        &mut self,
        points: &[PenPoint],
        left: f64,
        centre: f64,
        slope: f64,
        kind: &str,
    ) -> (Vec<u32>, [f64; 4]) {
        let (min_x, min_y, max_y) = points.iter().fold((f64::MAX, f64::MAX, f64::MIN), |a, p| {
            (a.0.min(p.x), a.1.min(p.y), a.2.max(p.y))
        });
        let place = Place {
            left,
            baseline: centre,
            engine_baseline: (min_y + max_y) / 2.,
            slope,
            scale: 1.,
            shear: 0.,
        };
        let mut strokes: Vec<Vec<&PenPoint>> = Vec::new();
        for (k, p) in points.iter().enumerate() {
            if p.pen_down == 0 || k == 0 {
                strokes.push(Vec::new());
            }
            strokes.last_mut().unwrap().push(p);
        }
        let (mut ids, mut last_end) = (Vec::new(), None::<f64>);
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for run in strokes {
            let pts: Vec<Point> = run.iter().map(|p| place.point(p, min_x)).collect();
            let r = bbox(&pts);
            b = [
                b[0].min(r[0]),
                b[1].min(r[1]),
                b[2].max(r[2]),
                b[3].max(r[3]),
            ];
            let gap = last_end.map_or(40., |e| run[0].time_ms - e);
            last_end = Some(run.last().unwrap().time_ms);
            ids.push(self.push(pts, Class::Maths, kind, "maths".into(), gap));
        }
        (ids, b)
    }

    /// One generated formula (held-out prompts left out by the grammar).
    fn formula(
        &mut self,
        left: f64,
        baseline: f64,
        slope: f64,
        kind: &str,
        region: usize,
        max_symbols: usize,
    ) -> Result<[f64; 4]> {
        let limits = Limits {
            max_depth: 3,
            max_symbols,
        };
        for _ in 0..32 {
            let page = formula::sample(&mut self.rng, limits, None, Grammar::One);
            let row = &page.lines[self.rng.usize(..page.lines.len())];
            let options = self.hand.formula_options(&mut self.rng);
            let Ok((points, latex)) = formula_line(row, self.rng.u64(..), &options) else {
                continue;
            };
            let h = points
                .iter()
                .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.y), a.1.max(p.y)));
            let h = h.1 - h.0;
            let centre = baseline - 0.5 * self.body + (h / 2. - 1.5 * self.body).max(0.);
            let (ids, b) = self.formula_ink(&points, left, centre, slope, "maths");
            let m = self.math.len();
            self.math.push(DocumentMath {
                latex: latex.clone(),
                strokes: ids,
                kind: kind.into(),
                region,
            });
            self.regions[region].math.push(m);
            self.formulas.push(latex);
            return Ok(b);
        }
        Err("no formula could be laid out".into())
    }

    /// A braced system of 2 or 3 linear equations. Rows that are formulas
    /// of a real prompt list, or a whole such system, are drawn again.
    ///
    /// With `rich_systems`, half the systems are parametric (`x(t) = 3t`,
    /// one row a fraction `\frac{2t - 1}{3}`), rows are spaced by their
    /// height, the brace is drawn first or last and the rows top-down or
    /// bottom-up. Without it, no extra random draw is made.
    fn system(
        &mut self,
        left: f64,
        top_baseline: f64,
        slope: f64,
        pitch: f64,
        region: usize,
    ) -> Result<f64> {
        let held = inkcommons_eval::heldout::math_formulas();
        let canonical = |s: &str| -> Option<(inkcommons_math::Row, String)> {
            let row = inkcommons_math::latex::parse(s).ok()?;
            let c = inkcommons_math::latex::canonical(&row);
            (!held.contains(&inkcommons_eval::heldout::key(&c))).then_some((row, c))
        };
        'draw: for _ in 0..32 {
            let parametric = self.rich_systems && self.rng.f64() < 0.5;
            let n = 2 + usize::from(self.rng.f64() < if parametric { 0.6 } else { 0.35 });
            let vars = [["x", "y", "z"], ["a", "b", "c"], ["u", "v", "w"]][self.rng.usize(..3)];
            let mut rows = Vec::new();
            if parametric {
                let p = ["t", "s"][self.rng.usize(..2)];
                let fraction = self.rng.usize(..n);
                for (k, v) in vars.iter().take(n).enumerate() {
                    let a = self.rng.i32(1..=9);
                    let b = self.rng.i32(-9..=9);
                    let a = if a == 1 { String::new() } else { a.to_string() };
                    let b = match b {
                        0 => String::new(),
                        b if b < 0 => format!("-{}", -b),
                        b => format!("+{b}"),
                    };
                    let line = if self.rng.f64() < 0.3 && b.is_empty() {
                        format!("{}-{p}", self.rng.i32(1..=9))
                    } else {
                        format!("{a}{p}{b}")
                    };
                    let right = if k == fraction {
                        format!("\\frac{{{line}}}{{{}}}", self.rng.i32(2..=9))
                    } else {
                        line
                    };
                    let Some(r) = canonical(&format!("{v}({p})={right}")) else {
                        continue 'draw;
                    };
                    rows.push(r);
                }
            }
            for _ in 0..if parametric { 0 } else { n } {
                let mut s = String::new();
                for (k, v) in vars.iter().take(n).enumerate() {
                    let c = self.rng.i32(-9..=9);
                    if c == 0 {
                        continue;
                    }
                    let sign = if c < 0 {
                        "-"
                    } else if s.is_empty() {
                        ""
                    } else {
                        "+"
                    };
                    let coef = if c.abs() == 1 {
                        String::new()
                    } else {
                        c.abs().to_string()
                    };
                    s.push_str(&format!("{sign}{coef}{v}"));
                    let _ = k;
                }
                if s.is_empty() {
                    continue 'draw;
                }
                s.push_str(&format!("={}", self.rng.i32(-20..=20)));
                let Some(r) = canonical(&s) else {
                    continue 'draw;
                };
                rows.push(r);
            }
            let latex = format!(
                "\\begin{{cases}} {} \\end{{cases}}",
                rows.iter()
                    .map(|r| r.1.clone())
                    .collect::<Vec<_>>()
                    .join(" \\\\ ")
            );
            if held.contains(&inkcommons_eval::heldout::key(&latex)) {
                continue;
            }
            let options = self.hand.formula_options(&mut self.rng);
            let mut written = Vec::new();
            for (row, _) in &rows {
                let Ok((points, _)) = formula_line(row, self.rng.u64(..), &options) else {
                    continue 'draw;
                };
                written.push(points);
            }
            // The brace first, then the rows, top to bottom (rich: varied).
            let (brace_last, bottom_up) = if self.rich_systems {
                (self.rng.f64() < 0.5, self.rng.f64() < 0.5)
            } else {
                (false, false)
            };
            // Rich: the next baseline leaves room for both rows' heights.
            let heights: Vec<f64> = written
                .iter()
                .map(|points| {
                    let (lo, hi) = points
                        .iter()
                        .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.y), a.1.max(p.y)));
                    hi - lo
                })
                .collect();
            let mut baselines: Vec<f64> = (0..n).map(|k| top_baseline + k as f64 * pitch).collect();
            if self.rich_systems {
                for k in 1..n {
                    let step = pitch.max(0.5 * (heights[k - 1] + heights[k]) + 0.4 * self.body);
                    baselines[k] = baselines[k - 1] + step;
                }
            }
            let rows_left = left + 0.9 * self.body;
            let mut top = top_baseline - 1.6 * self.body;
            let mut bottom = baselines[n - 1] + 0.6 * self.body;
            if self.rich_systems {
                let centre = |k: usize| baselines[k] - 0.5 * self.body;
                top = top.min(centre(0) - 0.5 * heights[0]);
                bottom = bottom.max(centre(n - 1) + 0.5 * heights[n - 1]);
            }
            let (w, mid) = (0.6 * self.body, (top + bottom) / 2.);
            let brace: Vec<(f64, f64)> = [
                (1.0, 0.),
                (0.55, 0.04),
                (0.45, 0.2),
                (0.45, 0.4),
                (0.15, 0.5),
                (0.45, 0.6),
                (0.45, 0.8),
                (0.55, 0.96),
                (1.0, 1.),
            ]
            .iter()
            .map(|&(u, v)| {
                (
                    left + u * w,
                    top + v * (bottom - top) + slope * (left + u * w) + 0. * mid,
                )
            })
            .collect();
            let mut ids = Vec::new();
            if !brace_last {
                self.clock += 300. + 400. * self.rng.f64();
                ids.push(self.polyline(&brace, "brace", Class::Maths, 200.));
            }
            let mut b_bottom = bottom;
            let order: Vec<usize> = if bottom_up {
                (0..n).rev().collect()
            } else {
                (0..n).collect()
            };
            for k in order {
                let (s, b) = self.formula_ink(
                    &written[k],
                    rows_left,
                    baselines[k] - 0.5 * self.body,
                    slope,
                    "maths",
                );
                ids.extend(s);
                b_bottom = b_bottom.max(b[3]);
            }
            if brace_last {
                self.clock += 300. + 400. * self.rng.f64();
                ids.push(self.polyline(&brace, "brace", Class::Maths, 200.));
                ids.sort_unstable();
            }
            let m = self.math.len();
            self.math.push(DocumentMath {
                latex: latex.clone(),
                strokes: ids,
                kind: "system".into(),
                region,
            });
            self.regions[region].math.push(m);
            self.formulas.push(latex);
            return Ok(b_bottom);
        }
        Err("no system could be laid out".into())
    }

    /// A generated diagram in the box `[x0, x1] x [y0, y1]`, as in
    /// `inksynth pages`.
    fn diagram(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, region: usize) {
        let kinds = ["box-arrow-circle", "axes-curve", "triangle"];
        let kind = kinds[self.rng.usize(..kinds.len())];
        let (w, h) = (x1 - x0, y1 - y0);
        let at = |u: f64, v: f64| (x0 + u * w, y0 + v * h);
        let rect = |a: (f64, f64), b: (f64, f64)| vec![a, (b.0, a.1), b, (a.0, b.1), a];
        let mut paths: Vec<Vec<(f64, f64)>> = Vec::new();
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
                            at(u, 0.5 - 0.35 * (std::f64::consts::TAU * (u + phase)).sin())
                        })
                        .collect(),
                );
            }
            _ => {
                let top = 0.2 + 0.6 * self.rng.f64();
                paths.push(vec![at(0., 1.), at(1., 1.), at(top, 0.), at(0., 1.)]);
                paths.push(vec![at(top, 0.), at(top, 1.)]);
            }
        }
        let mut ids = Vec::new();
        for path in paths {
            let gap = 120. + 200. * self.rng.f64();
            ids.push(self.polyline(&path, kind, Class::Drawing, gap));
        }
        let d = self.drawings.len();
        self.drawings.push(DocumentDrawing {
            kind: kind.into(),
            strokes: ids,
            targets: vec![],
            region,
        });
        self.regions[region].drawings.push(d);
    }
}

/// Resample every stroke at `rate` Hz by linear interpolation in time.
fn resample(ink: &mut Ink, rate: f64) {
    let dt = 1000. / rate;
    for s in &mut ink.strokes {
        let pts = &s.points;
        if pts.len() < 2 {
            continue;
        }
        let t0 = f64::from(pts[0].t.unwrap_or(0.));
        let t1 = f64::from(pts.last().unwrap().t.unwrap_or(0.));
        let n = (((t1 - t0) / dt).floor() as usize).max(1);
        let mut out = Vec::with_capacity(n + 2);
        let mut j = 0;
        for k in 0..=n {
            let t = t0 + k as f64 * dt;
            while j + 1 < pts.len() - 1 && f64::from(pts[j + 1].t.unwrap_or(0.)) < t {
                j += 1;
            }
            let (a, b) = (&pts[j], &pts[j + 1]);
            let (ta, tb) = (f64::from(a.t.unwrap_or(0.)), f64::from(b.t.unwrap_or(0.)));
            let f = if tb > ta {
                ((t - ta) / (tb - ta)).clamp(0., 1.)
            } else {
                0.
            } as f32;
            out.push(Point {
                x: a.x + f * (b.x - a.x),
                y: a.y + f * (b.y - a.y),
                t: Some(t as f32),
                pressure: a.pressure.zip(b.pressure).map(|(p, q)| p + f * (q - p)),
            });
        }
        // Keep the pen-up point: the stroke ends where it ended.
        if (t1 - (t0 + n as f64 * dt)) > 1e-6 {
            out.push(*pts.last().unwrap());
        }
        s.points = out;
    }
}

/// Inputs shared by every document of a run.
pub struct Inputs {
    writers: WriterBounds<[f64; 2]>,
    style: crate::style::StyleConfig,
    population: Option<Population>,
    layout: Value,
    pools: Pools,
    words: Pools,
    rich_systems: bool,
}

pub struct Generated {
    pub truth: DocumentTruth,
    pub ink: Ink,
    pub inkml: String,
    pub texts: Vec<String>,
    pub formulas: Vec<String>,
    /// The writer's body height in ink units: the render scale.
    pub body: f64,
}

/// Body height and baseline of a writer, from its own `nu`.
fn calibrate(hand: &Hand) -> Result<(f64, f64)> {
    let g = hand
        .gesture("nu", 0)
        .map_err(|e| format!("calibration: {e}"))?;
    let (lo, hi) = g
        .points
        .iter()
        .filter(|p| p.pen_down != 0)
        .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.y), a.1.max(p.y)));
    Ok((hi - lo, hi))
}

/// The writer of a document: a population writer of a group of the split
/// (with probability [POPULATION_SHARE] when a population is given), or a
/// school hand of the split with a pen drawn from the writer bounds.
fn writer(inputs: &Inputs, split: usize, rng: &mut Rng) -> (Hand, DocumentWriter) {
    if let Some(p) = &inputs.population {
        if rng.f64() < POPULATION_SHARE {
            // Every split owns a group (checked in [generate]); a draw outside
            // the split's groups is redrawn.
            for _ in 0..10_000 {
                let w = style::draw(&inputs.style, Some(p), rng.u64(..));
                let Some(g) = w.record["group"].as_u64().map(|g| g as usize) else {
                    continue;
                };
                if group_split(g, p.groups.len()) == split {
                    let label = DocumentWriter {
                        source: "population".into(),
                        hand: w.record["hand"].as_str().unwrap_or("traditionnelle").into(),
                        group: Some(g),
                    };
                    return (Hand::Styled(Box::new(w)), label);
                }
            }
        }
    }
    let hands = split_hands(split);
    let hand = hands[rng.usize(..hands.len())];
    let pen = inputs.writers.draw(rng.u64(..)).pen(hand);
    (
        Hand::Engine(hand, pen),
        DocumentWriter {
            source: "engine".into(),
            hand: hand.name().into(),
            group: None,
        },
    )
}

/// One document. Everything is drawn from its seed and stratum.
pub fn document(split: usize, index: usize, seed: u64, inputs: &Inputs) -> Result<Generated> {
    let seed = document_seed(seed, split, index);
    let mut rng = Rng::with_seed(seed);
    let language = index % 2;
    let templates = split_templates(split);
    let template = templates[(index / 2) % templates.len()];
    let (ruling, pitch) = RULINGS[(index / 2 + index / (2 * templates.len())) % RULINGS.len()];
    let (hand, label) = writer(inputs, split, &mut rng);
    let (body, engine_baseline) = calibrate(&hand)?;
    let layout = LayoutStyle::draw(&inputs.layout, rng.u64(..));
    let slope = 0.03 * (2. * rng.f64() - 1.);
    let slant_drift = 0.012 * (2. * rng.f64() - 1.);
    let pressure = 0.75 + 0.45 * rng.f64();
    let rate = RATES[rng.usize(..RATES.len())];
    let pitch_b = pitch.map(|p| p * body);
    let top = 3. * body;
    let hint = pitch_b.map(|p| Hint {
        origin: [0., top as f32],
        slope: slope as f32,
        spacing: p as f32,
    });
    let knobs = json!({
        "slope": slope, "slant_drift_per_row": slant_drift, "pressure_factor": pressure,
        "sampling_rate_hz": rate, "layout": {
            "line_spacing": layout.line_spacing, "line_spacing_sd": layout.line_spacing_sd,
            "margin_drift": layout.margin_drift, "margin_sd": layout.margin_sd,
            "baseline_bow": layout.baseline_bow, "word_offset_sd": layout.word_offset_sd,
            "size_along_line": layout.size_along_line, "size_down_page": layout.size_down_page,
        },
    });
    let mut d = Doc {
        rng,
        rich_systems: inputs.rich_systems,
        hand,
        body,
        pool: &inputs.pools[split][language],
        words: &inputs.words[split][language],
        layout,
        pressure,
        ink: Ink::default(),
        classes: vec![],
        kinds: vec![],
        written: vec![],
        clock: 0.,
        regions: vec![],
        lines: vec![],
        bases: vec![],
        math: vec![],
        drawings: vec![],
        marks: vec![],
        boxes: vec![],
        texts: vec![],
        formulas: vec![],
    };
    let margin = (1.0 + 1.5 * d.rng.f64()) * body;
    let mut row = 0usize;
    let mut row_y = top;
    // Next row: the ruling's pitch, or the drawn line spacing on plain
    // paper. Each row has its own scale (size drift down the page) and
    // slant (slant drift).
    let advance = |d: &mut Doc, row: &mut usize, row_y: &mut f64| {
        *row += 1;
        *row_y += match pitch_b {
            Some(p) => p,
            None => {
                (d.layout.line_spacing
                    + d.layout.line_spacing_sd * crate::style::normal(&mut d.rng))
                .max(2.2)
                    * body
            }
        };
    };
    let place_at = |d: &mut Doc, row: usize, y: f64, indent: f64| -> Place {
        let wander = if pitch.is_none() {
            0.15 * body * (2. * d.rng.f64() - 1.)
        } else {
            0.05 * body * (2. * d.rng.f64() - 1.)
        };
        let start = d.layout.margin_drift * row as f64
            + d.layout.margin_sd * crate::style::normal(&mut d.rng);
        Place {
            left: margin + indent + start.max(-0.5) * body * 0.3,
            baseline: y + wander,
            engine_baseline,
            slope,
            scale: (1. + d.layout.size_down_page * (row as f64 - 4.)).clamp(0.7, 1.3),
            shear: slant_drift * row as f64,
        }
    };
    let mut right_edge = margin;
    // Lines a margin note may comment on: line index and baseline.
    let mut commented: Vec<(usize, f64)> = Vec::new();
    for &block in template.blocks {
        d.clock += 500. + 1200. * d.rng.f64();
        match block {
            Heading => {
                let r = d.region("heading");
                let n = 1 + d.rng.usize(..3);
                let p = d.short_text(n, 24)?;
                let indent = d.rng.f64() * 2. * body;
                let place = place_at(&mut d, row, row_y, indent);
                let (line, right) = d.commit(&p, place, "heading", r, 0.3)?;
                right_edge = right_edge.max(right);
                if d.rng.f64() < 0.6 {
                    let last = d.lines[line].words.len() - 1;
                    d.markup("underline", line, 0, last, r);
                }
                advance(&mut d, &mut row, &mut row_y);
            }
            Paragraph(n) => {
                let r = d.region("paragraph");
                for k in 0..n {
                    let indent = if k == 0 && d.rng.f64() < 0.5 {
                        1.5 * body
                    } else {
                        0.
                    };
                    let p = d.prepare_from_pool(MAX_CHARS, "")?;
                    let place = place_at(&mut d, row, row_y, indent);
                    let (line, mut right) = d.commit(&p, place, "paragraph", r, 0.4)?;
                    let words = d.lines[line].words.len();
                    if words > 1 && d.rng.f64() < 0.15 {
                        let w = d.rng.usize(..words);
                        d.markup("crossing-out", line, w, w, r);
                    } else if words > 1 && d.rng.f64() < 0.1 {
                        let w = d.rng.usize(..words);
                        d.markup("underline", line, w, w, r);
                    }
                    if d.rng.f64() < 0.25 {
                        let b =
                            d.formula(right + 0.9 * body, place.baseline, slope, "inline", r, 10)?;
                        right = right.max(b[2]);
                    }
                    right_edge = right_edge.max(right);
                    commented.push((line, place.baseline));
                    advance(&mut d, &mut row, &mut row_y);
                }
            }
            List(n) => {
                let r = d.region("list");
                let numbered = d.rng.f64() < 0.5;
                for k in 0..n {
                    let prefix = if numbered {
                        format!("{}. ", k + 1)
                    } else {
                        "- ".into()
                    };
                    let p = d.prepare_from_pool(MAX_CHARS - 4, &prefix)?;
                    let place = place_at(&mut d, row, row_y, 0.8 * body);
                    let (line, right) = d.commit(&p, place, "list-item", r, 0.4)?;
                    right_edge = right_edge.max(right);
                    commented.push((line, place.baseline));
                    advance(&mut d, &mut row, &mut row_y);
                }
            }
            Display => {
                let r = d.region("display-formula");
                let left = margin + (2. + 3. * d.rng.f64()) * body;
                // Half a body lower: room under the previous line's descenders.
                let b = d.formula(left, row_y + 0.5 * body, slope, "display", r, 24)?;
                right_edge = right_edge.max(b[2]);
                advance(&mut d, &mut row, &mut row_y);
                while row_y - ASCENDER * body < b[3] {
                    advance(&mut d, &mut row, &mut row_y);
                }
            }
            System => {
                let r = d.region("system");
                let left = margin + (1. + 3. * d.rng.f64()) * body;
                let sys_pitch = pitch_b.unwrap_or(2.6 * body).max(2.4 * body);
                let bottom = d.system(left, row_y + 0.5 * body, slope, sys_pitch, r)?;
                advance(&mut d, &mut row, &mut row_y);
                while row_y - ASCENDER * body < bottom {
                    advance(&mut d, &mut row, &mut row_y);
                }
            }
            Table => {
                let r = d.region("table");
                let (nr, nc) = (2 + d.rng.usize(..2), 2 + d.rng.usize(..2));
                let mut cells = Vec::new();
                for i in 0..nr {
                    for _ in 0..nc {
                        let p = if i > 0 && d.rng.f64() < 0.4 {
                            let n = d.rng.u32(1..1000).to_string();
                            match d.prepare(&n) {
                                Some(p) => p,
                                None => d.short_text(1, 10)?,
                            }
                        } else {
                            d.short_text(1, 10)?
                        };
                        cells.push(p);
                    }
                }
                let widths: Vec<f64> = (0..nc)
                    .map(|j| {
                        (0..nr).map(|i| cells[i * nc + j].width).fold(0., f64::max) + 1.2 * body
                    })
                    .collect();
                let row_h = pitch_b.unwrap_or(3.0 * body).max(2.6 * body);
                let x0 = margin + body;
                let y0 = row_y - row_h + 0.6 * body;
                let total: f64 = widths.iter().sum();
                // Rules first: the frame, then row and column rules.
                let mut rules: Vec<Vec<(f64, f64)>> = vec![vec![
                    (x0, y0),
                    (x0 + total, y0),
                    (x0 + total, y0 + nr as f64 * row_h),
                    (x0, y0 + nr as f64 * row_h),
                    (x0, y0),
                ]];
                for i in 1..nr {
                    let y = y0 + i as f64 * row_h;
                    rules.push(vec![(x0, y), (x0 + total, y)]);
                }
                let mut x = x0;
                for w in &widths[..nc - 1] {
                    x += w;
                    rules.push(vec![(x, y0), (x, y0 + nr as f64 * row_h)]);
                }
                let mut ids = Vec::new();
                for path in rules {
                    let tilted: Vec<(f64, f64)> =
                        path.iter().map(|&(x, y)| (x, y + slope * x)).collect();
                    let gap = 150. + 200. * d.rng.f64();
                    ids.push(d.polyline(&tilted, "table-rules", Class::Drawing, gap));
                }
                let k = d.drawings.len();
                d.drawings.push(DocumentDrawing {
                    kind: "table-rules".into(),
                    strokes: ids,
                    targets: vec![],
                    region: r,
                });
                d.regions[r].drawings.push(k);
                for i in 0..nr {
                    let mut x = x0;
                    for j in 0..nc {
                        let p = &cells[i * nc + j];
                        let place = Place {
                            left: x + 0.5 * body,
                            baseline: y0 + (i as f64 + 1.) * row_h - 0.6 * body,
                            engine_baseline,
                            slope,
                            scale: 1.,
                            shear: slant_drift * (row + i) as f64,
                        };
                        d.commit(p, place, "table-cell", r, 0.2)?;
                        x += widths[j];
                    }
                }
                right_edge = right_edge.max(x0 + total);
                let bottom = y0 + nr as f64 * row_h;
                advance(&mut d, &mut row, &mut row_y);
                while row_y - ASCENDER * body < bottom {
                    advance(&mut d, &mut row, &mut row_y);
                }
            }
            Diagram => {
                let r = d.region("diagram");
                let y0 = row_y - 1.4 * body;
                advance(&mut d, &mut row, &mut row_y);
                advance(&mut d, &mut row, &mut row_y);
                let x0 = margin + 2. * body * d.rng.f64();
                let w = (6. + 6. * d.rng.f64()) * body;
                d.diagram(x0, y0, x0 + w, row_y - 1.6 * body, r);
                right_edge = right_edge.max(x0 + w);
            }
            Margin => {
                if commented.is_empty() {
                    continue;
                }
                let r = d.region("margin-note");
                let (target, baseline) = commented[d.rng.usize(..commented.len())];
                let n = 1 + d.rng.usize(..2);
                let p = d.short_text(n, 16)?;
                let left = right_edge + (2.5 + 1.5 * d.rng.f64()) * body;
                let place = Place {
                    left,
                    baseline: baseline - 0.4 * body,
                    engine_baseline,
                    slope,
                    scale: 0.8,
                    shear: 0.,
                };
                d.clock += 1500. + 1500. * d.rng.f64();
                d.commit(&p, place, "margin-note", r, 0.2)?;
                if d.rng.f64() < 0.6 {
                    // An arrow from the note to the end of the line.
                    let tip_x = d.boxes[target].last().unwrap()[2] + 0.4 * body;
                    let y = baseline - 0.6 * body + slope * tip_x;
                    let from = (left - 0.4 * body, baseline - 0.8 * body + slope * left);
                    let path = vec![from, (tip_x, y)];
                    let gap = 200. + 200. * d.rng.f64();
                    let shaft = d.polyline(&path, "arrow", Class::Drawing, gap);
                    let (dx, dy) = (tip_x - from.0, y - from.1);
                    let len = dx.hypot(dy).max(1e-6);
                    let (ux, uy) = (dx / len, dy / len);
                    let a = 0.5 * body;
                    let head = vec![
                        (tip_x - a * ux - 0.5 * a * uy, y - a * uy + 0.5 * a * ux),
                        (tip_x, y),
                        (tip_x - a * ux + 0.5 * a * uy, y - a * uy - 0.5 * a * ux),
                    ];
                    let head = d.polyline(&head, "arrow", Class::Drawing, 60.);
                    let k = d.drawings.len();
                    d.drawings.push(DocumentDrawing {
                        kind: "arrow".into(),
                        strokes: vec![shaft, head],
                        targets: vec![[target, 0]],
                        region: r,
                    });
                    d.regions[r].drawings.push(k);
                }
            }
        }
    }
    resample(&mut d.ink, rate);
    let id = format!("{}-{index:05}", SPLITS[split]);
    let truth = DocumentTruth {
        version: DOCUMENT_TRUTH_VERSION,
        id: id.clone(),
        split: SPLITS[split].into(),
        seed,
        writer: label,
        template: template.id.into(),
        language: LANGUAGES[language].into(),
        ruling: ruling.into(),
        hint,
        knobs,
        regions: d.regions,
        lines: d.lines,
        math: d.math,
        drawings: d.drawings,
        marks: d.marks,
        classes: d.classes,
        kinds: d.kinds,
        written: d.written,
    };
    truth.validate()?;
    let source = json!({
        "generator": "inksynth documents", "version": VERSION, "id": id, "seed": seed,
        "writer": truth.writer_label(), "template": truth.template, "language": truth.language,
        "ruling": truth.ruling, "synthetic": true,
    });
    let inkml = inkcommons_inkml::write(&d.ink, &[("source", &source.to_string())]);
    Ok(Generated {
        body: d.body,
        truth,
        ink: d.ink,
        inkml,
        texts: d.texts,
        formulas: d.formulas,
    })
}

/// Per split, one list per language.
type Pools = Vec<[Vec<String>; 2]>;
/// A document drawn by a worker, with its line images when rendered.
type Built = std::result::Result<(Generated, Option<Value>), String>;

/// Text lines and short words of the register per split and language:
/// training lines without held-out prompt texts, validation lines, test
/// lines. Words are lowercase letters only, 2 to 10 letters long.
fn pools(register: &[Source]) -> Result<(Pools, Pools)> {
    let (mut lines, mut words) = (Vec::new(), Vec::new());
    for split in 0..3 {
        let pick = |language: &str| -> Result<(Vec<String>, Vec<String>)> {
            let s = register
                .iter()
                .find(|s| s.id == format!("inkcommons-{language}"))
                .ok_or("missing register source")?;
            let pool: Vec<String> = s.splits()[split]
                .1
                .lines
                .iter()
                .filter(|l| split > 0 || inkcommons_eval::heldout::place(l).is_none())
                .filter(|l| l.chars().count() <= MAX_CHARS)
                .cloned()
                .collect();
            let mut w: Vec<String> = pool
                .iter()
                .flat_map(|l| l.split_whitespace())
                .map(|w| w.trim_matches(|c: char| !c.is_alphabetic()).to_lowercase())
                .filter(|w| {
                    (2..=10).contains(&w.chars().count()) && w.chars().all(char::is_alphabetic)
                })
                .collect();
            w.sort();
            w.dedup();
            if pool.is_empty() || w.is_empty() {
                return Err(format!("empty {language} pool for split {split}").into());
            }
            Ok((pool, w))
        };
        let (fr, en) = (pick("fr")?, pick("en")?);
        lines.push([fr.0, en.0]);
        words.push([fr.1, en.1]);
    }
    Ok((lines, words))
}

// ---- images --------------------------------------------------------------

/// Grey image of `strokes` of `ink`, `px` pixels per body height, ink dark
/// on white with a margin, and the ruling's baselines in light grey when
/// `hint` is given. Returns width, height and pixels.
fn render(
    ink: &Ink,
    strokes: &[u32],
    body: f64,
    px: f64,
    hint: Option<Hint>,
) -> (u32, u32, Vec<u8>) {
    let s = px / body;
    let b = bbox(
        strokes
            .iter()
            .flat_map(|&i| &ink.strokes[i as usize].points),
    );
    let pad = 0.8 * body;
    let (x0, y0) = (b[0] - pad, b[1] - pad);
    let w = (((b[2] - b[0] + 2. * pad) * s).ceil() as u32).clamp(8, 4096);
    let h = (((b[3] - b[1] + 2. * pad) * s).ceil() as u32).clamp(8, 4096);
    let mut cover = vec![0f32; (w * h) as usize];
    let radius = (0.07 * px).max(0.9);
    let mut stamp = |x: f64, y: f64, r: f64| {
        let (cx, cy) = ((x - x0) * s, (y - y0) * s);
        let (lo_x, hi_x) = (
            (cx - r - 1.).floor().max(0.) as u32,
            ((cx + r + 1.).ceil() as u32).min(w - 1),
        );
        let (lo_y, hi_y) = (
            (cy - r - 1.).floor().max(0.) as u32,
            ((cy + r + 1.).ceil() as u32).min(h - 1),
        );
        for py in lo_y..=hi_y {
            for px_ in lo_x..=hi_x {
                let dist = (f64::from(px_) + 0.5 - cx).hypot(f64::from(py) + 0.5 - cy);
                let c = (r + 0.5 - dist).clamp(0., 1.) as f32;
                let k = (py * w + px_) as usize;
                cover[k] = cover[k].max(c);
            }
        }
    };
    for &i in strokes {
        let pts = &ink.strokes[i as usize].points;
        for (k, p) in pts.iter().enumerate() {
            let r = radius * (0.6 + 0.8 * f64::from(p.pressure.unwrap_or(0.5)));
            let q = if k == 0 { p } else { &pts[k - 1] };
            let n = ((f64::from(p.x - q.x).hypot(f64::from(p.y - q.y)) * s / 0.5).ceil() as usize)
                .max(1);
            for j in 0..=n {
                let f = j as f64 / n as f64;
                stamp(
                    f64::from(q.x) + f * f64::from(p.x - q.x),
                    f64::from(q.y) + f * f64::from(p.y - q.y),
                    r,
                );
            }
        }
    }
    let mut pixels = vec![255u8; (w * h) as usize];
    if let Some(hint) = hint {
        for py in 0..h {
            for px_ in 0..w {
                let (x, y) = (
                    x0 + (f64::from(px_) + 0.5) / s,
                    y0 + (f64::from(py) + 0.5) / s,
                );
                let rel = y - f64::from(hint.origin[1]) - f64::from(hint.slope) * x;
                let m = rel.rem_euclid(f64::from(hint.spacing));
                if m * s < 1. {
                    pixels[(py * w + px_) as usize] = 200;
                }
            }
        }
    }
    for (p, c) in pixels.iter_mut().zip(&cover) {
        *p = (f32::from(*p) * (1. - c) + 25. * c) as u8;
    }
    (w, h, pixels)
}

/// Write a grey PNG and return the SHA-256 of its bytes.
fn write_png(path: &Path, (w, h, pixels): (u32, u32, Vec<u8>)) -> Result<String> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, w, h);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&pixels)?;
    }
    fs::write(path, &bytes)?;
    Ok(hex::encode(Sha256::digest(&bytes)))
}

/// Page image and one image per text line (its words, and the
/// crossings-out and underlines on it). Returns the index entries.
fn images(out: &Path, split: &str, g: &Generated) -> Result<Value> {
    let (t, body) = (&g.truth, g.body);
    let dir = out.join(split).join("images");
    fs::create_dir_all(&dir)?;
    let all: Vec<u32> = (0..t.classes.len() as u32).collect();
    let page = format!("{split}/images/{}.png", t.id);
    let page_sha256 = write_png(&out.join(&page), render(&g.ink, &all, body, 14., t.hint))?;
    let mut lines = Vec::new();
    for (i, l) in t.lines.iter().enumerate() {
        let mut strokes: Vec<u32> = l.words.concat();
        for dr in &t.drawings {
            if matches!(dr.kind.as_str(), "crossing-out" | "underline")
                && dr.targets.iter().any(|x| x[0] == i)
            {
                strokes.extend(&dr.strokes);
            }
        }
        strokes.sort_unstable();
        let path = format!("{split}/images/{}-{i:02}.png", t.id);
        let image_sha256 = write_png(&out.join(&path), render(&g.ink, &strokes, body, 22., None))?;
        // The same strokes as ink, for online read-backs of the line.
        let ink = Ink {
            strokes: strokes
                .iter()
                .map(|&s| g.ink.strokes[s as usize].clone())
                .collect(),
        };
        let inkml = format!("{split}/images/{}-{i:02}.inkml", t.id);
        let line_ink = inkcommons_inkml::write(&ink, &[]);
        fs::write(out.join(&inkml), &line_ink)?;
        lines.push(json!({"line": i, "image": path, "image_sha256": image_sha256, "inkml": inkml, "inkml_sha256": sha256(&line_ink), "text": l.text, "reading": t.reading(i), "role": l.role}));
    }
    Ok(json!({"page": page, "page_sha256": page_sha256, "lines": lines}))
}

/// What to generate. `Options::default()` is the published corpus without a
/// population or a source commit.
pub struct Options {
    pub seed: u64,
    pub counts: [usize; 3],
    pub population: Option<PathBuf>,
    pub layout: Option<PathBuf>,
    pub render: Vec<String>,
    pub jobs: usize,
    /// Commit of this repository that holds the generator, for the manifest.
    pub source_commit: Option<String>,
    /// Opt in: some systems are parametric, with a fraction in a row and
    /// rows spaced by their height, and their brace and rows are written
    /// in varied orders (brace last, rows from the bottom up). Off, the
    /// documents are those of the published corpus.
    pub rich_systems: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            seed: DEFAULT_SEED,
            counts: DEFAULT_COUNTS,
            population: None,
            layout: None,
            render: Vec::new(),
            jobs: std::thread::available_parallelism().map_or(1, |n| n.get()),
            source_commit: None,
            rich_systems: false,
        }
    }
}

pub fn main(mut args: impl Iterator<Item = String>) -> Result<()> {
    let (mut out, mut o) = (None, Options::default());
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(USAGE);
        match flag.as_str() {
            "--out" => out = Some(PathBuf::from(value()?)),
            "--seed" => o.seed = value()?.parse()?,
            "--train" => o.counts[0] = value()?.parse()?,
            "--valid" => o.counts[1] = value()?.parse()?,
            "--test" => o.counts[2] = value()?.parse()?,
            "--population" => o.population = Some(PathBuf::from(value()?)),
            "--page-layout" => o.layout = Some(PathBuf::from(value()?)),
            "--render" => o.render = value()?.split(',').map(String::from).collect(),
            "--jobs" => o.jobs = value()?.parse::<usize>()?.max(1),
            "--source-commit" => {
                let c = value()?;
                if c.len() != 40 || !c.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Err("--source-commit takes a full 40-digit commit hash".into());
                }
                o.source_commit = Some(c.to_ascii_lowercase());
            }
            "--rich-systems" => o.rich_systems = true,
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => return Err(USAGE.into()),
        }
    }
    let out = out.ok_or(USAGE)?;
    let counts = generate(&out, &o)?;
    println!(
        "{} train, {} valid and {} test documents in {}",
        counts[0],
        counts[1],
        counts[2],
        out.display()
    );
    Ok(())
}

/// Write every split and the manifest into the new directory `out`.
pub fn generate(out: &Path, o: &Options) -> Result<[usize; 3]> {
    let (seed, counts, jobs) = (o.seed, o.counts, o.jobs.max(1));
    let (population, layout, render) = (o.population.as_deref(), o.layout.as_deref(), &o.render);
    if counts.iter().any(|&n| n as u64 >= SEED_BLOCK) {
        return Err("document counts must be below 1000000".into());
    }
    if let Some(s) = render.iter().find(|s| !SPLITS.contains(&s.as_str())) {
        return Err(format!("--render: unknown split {s}").into());
    }
    let cfg: MathConfig = toml::from_str(MATH_DEFAULT)?;
    let style_cfg: crate::config::Config =
        toml::from_str(include_str!("../../../data/synth/m212/population.toml"))?;
    let mut style = style_cfg.style.ok_or("population config without [style]")?;
    style.source = crate::style::Source::Population;
    let (population, population_source) = match population {
        Some(p) => {
            let bytes = fs::read(p)?;
            let pop = Population::read(&bytes)?;
            let raw: Value = serde_json::from_slice(&bytes)?;
            let source = json!({
                "file": p.file_name().map(|n| n.to_string_lossy().into_owned()),
                "sha256": hex::encode(Sha256::digest(&bytes)),
                "writers": pop.writers, "groups": pop.groups.len(),
                "privacy": raw["privacy"], "tool": raw["tool"], "provenance": raw["source"],
            });
            if pop.groups.len() < 3 {
                return Err(
                    "--population needs at least 3 groups: one each for train, valid and test"
                        .into(),
                );
            }
            (Some(pop), source)
        }
        None => (None, Value::Null),
    };
    let (layout, layout_source) = match layout {
        Some(p) => {
            let bytes = fs::read(p)?;
            let v: Value = serde_json::from_slice(&bytes)?;
            if v["format"] != "inkcommons-style-profile"
                || v["scope"] != "population"
                || v["privacy"]["publishable"] != true
            {
                return Err("--page-layout needs a publishable population style profile".into());
            }
            (
                v,
                json!({"file": p.file_name().map(|n| n.to_string_lossy().into_owned()), "sha256": hex::encode(Sha256::digest(&bytes))}),
            )
        }
        None => {
            let v = default_layout();
            let s = json!({"default": true, "sha256": sha256(&v.to_string())});
            (v, s)
        }
    };
    let register = texts::check_with(TEXTS, embedded_list)
        .map_err(|e| e.join("\n"))?
        .source;
    let (pools, words) = pools(&register)?;
    let writer_bounds = json!(cfg.writer);
    let inputs = Inputs {
        writers: cfg.writer,
        style,
        population,
        layout,
        pools,
        words,
        rich_systems: o.rich_systems,
    };
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut splits = serde_json::Map::new();
    for (split, &count) in counts.iter().enumerate() {
        let name = SPLITS[split];
        fs::create_dir(out.join(name))?;
        let mut index = String::new();
        let mut tally = std::collections::BTreeMap::<String, u64>::new();
        let render_split = render.iter().any(|s| s == name);
        // Documents are drawn in parallel from their own seeds, then written
        // in order: the output does not depend on `jobs`.
        let next = std::sync::atomic::AtomicUsize::new(0);
        let mut built: Vec<Option<Built>> = (0..count).map(|_| None).collect();
        let slots = std::sync::Mutex::new(&mut built);
        std::thread::scope(|scope| {
            for _ in 0..jobs.min(count.max(1)) {
                scope.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= count {
                        break;
                    }
                    let r = document(split, i, seed, &inputs)
                        .and_then(|g| {
                            let images = if render_split {
                                Some(images(out, name, &g)?)
                            } else {
                                None
                            };
                            Ok((g, images))
                        })
                        .map_err(|e| e.to_string());
                    slots.lock().expect("no poisoned slot")[i] = Some(r);
                });
            }
        });
        for slot in built {
            let (g, images) = slot.ok_or("document not built")??;
            let t = &g.truth;
            let truth = serde_json::to_string_pretty(t)? + "\n";
            let (ink_path, truth_path) = (
                format!("{name}/{}.inkml", t.id),
                format!("{name}/{}.truth.json", t.id),
            );
            fs::write(out.join(&ink_path), &g.inkml)?;
            fs::write(out.join(&truth_path), &truth)?;
            *tally.entry("strokes".into()).or_default() += t.classes.len() as u64;
            *tally.entry("lines".into()).or_default() += t.lines.len() as u64;
            *tally.entry("marks".into()).or_default() += t.marks.len() as u64;
            *tally
                .entry(format!("writer={}", t.writer.source))
                .or_default() += 1;
            for r in &t.regions {
                *tally.entry(format!("region={}", r.kind)).or_default() += 1;
            }
            for m in &t.math {
                *tally.entry(format!("math={}", m.kind)).or_default() += 1;
            }
            for dr in &t.drawings {
                *tally.entry(format!("drawing={}", dr.kind)).or_default() += 1;
            }
            let mut row = json!({
                "id": t.id, "inkml": ink_path, "truth": truth_path, "seed": t.seed,
                "writer": t.writer_label(), "source": t.writer.source, "hand": t.writer.hand,
                "template": t.template, "language": t.language, "ruling": t.ruling,
                "strokes": t.classes.len(),
                "inkml_sha256": sha256(&g.inkml), "truth_sha256": sha256(&truth),
                "texts": g.texts, "formulas": g.formulas,
            });
            if let Some(images) = images {
                row["images"] = images;
            }
            index.push_str(&row.to_string());
            index.push('\n');
        }
        fs::write(out.join(name).join("index.jsonl"), &index)?;
        let seeds = (count > 0).then(|| {
            [
                document_seed(seed, split, 0),
                document_seed(seed, split, count - 1),
            ]
        });
        splits.insert(
            name.into(),
            json!({
                "documents": count, "counts": tally,
                "hands": split_hands(split).iter().map(|h| h.name()).collect::<Vec<_>>(),
                "population_groups": inputs.population.as_ref().map(|p| (0..p.groups.len()).filter(|&g| group_split(g, p.groups.len()) == split).collect::<Vec<_>>()),
                "templates": split_templates(split).iter().map(|t| t.id).collect::<Vec<_>>(),
                "seeds": seeds, "text_pool": TEXT_POOLS[split], "rendered": render_split,
                "index_sha256": sha256(&index),
            }),
        );
    }
    let templates: Vec<_> = TEMPLATES.iter().map(|t| json!({"id": t.id, "split": SPLITS[t.split], "blocks": t.blocks.iter().map(|b| format!("{b:?}")).collect::<Vec<_>>()})).collect();
    let manifest = json!({
        "version": 1, "kind": "documents", "synthetic": true, "generator": "inksynth documents",
        "generator_version": VERSION, "source_commit": o.source_commit, "crate_version": env!("CARGO_PKG_VERSION"),
        "engine_commit": engine_commit()?, "truth_version": DOCUMENT_TRUTH_VERSION,
        "seed": seed, "counts": {"train": counts[0], "valid": counts[1], "test": counts[2]},
        "inputs": {
            "texts_sha256": sha256(TEXTS), "math_config_sha256": sha256(MATH_DEFAULT),
            "grammar": Grammar::One.name(), "held_out_formulas": inkcommons_eval::heldout::FORMULA_FILTER,
            "held_out_texts": "removed from the training lines (inkcommons_eval::heldout::place)",
            "writer_bounds": writer_bounds, "population": population_source, "population_share": POPULATION_SHARE,
            "page_layout": layout_source, "max_chars": MAX_CHARS, "sampling_rates_hz": RATES,
        },
        "parameters": {"templates": templates, "rulings": RULINGS.iter().map(|(id, p)| json!({"id": id, "pitch_body_heights": p})).collect::<Vec<_>>(),
            "languages": LANGUAGES,
            "strata": "document i of a split with T templates: language i mod 2, template (i div 2) mod T, ruling (i div 2 + i div 2T) mod 4; writer drawn from the document seed"},
        "split_rule": format!(
            "Engine hands: train {:?}, valid {:?}, test {:?}. Population groups: test the last group, valid the one before it, train the rest. Templates are split as listed. Document seed = seed * {} + split * {} + index (0 train, 1 valid, 2 test). Text lines: train from the register's training lines without held-out prompt texts, valid from its validation lines, test from its test lines. The test split is fixed by its index_sha256 for the same seed, counts, inputs, engine commit and generator version, and is read once per milestone (eval/readings/synthetic-documents.tsv). The teacher filter never reads it.",
            split_hands(0).iter().map(|h| h.name()).collect::<Vec<_>>(),
            VALID_HANDS.iter().map(|h| h.name()).collect::<Vec<_>>(),
            TEST_HANDS.iter().map(|h| h.name()).collect::<Vec<_>>(),
            3 * SEED_BLOCK, SEED_BLOCK),
        "splits": splits,
        "sources": [
            {"id": "inkcommons-cursive", "licence": "MIT", "note": "Synthetic ink drawn by the engine at engine_commit. No real handwriting."},
            {"id": "data/texts.toml", "note": "Lines of the inkcommons-fr and inkcommons-en register sources"},
            {"id": "inksynth-math-grammar", "licence": "MIT", "note": "Formulas from crates/synth/src/formula.rs; systems of linear equations drawn here"},
        ],
    });
    let mut manifest = manifest;
    if o.rich_systems {
        // Only when on, so the published corpus keeps its manifest.
        manifest["inputs"]["rich_systems"] = json!(
            "parametric systems with a fraction in a row; brace first or last; rows top-down or bottom-up"
        );
    }
    fs::write(
        out.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)? + "\n",
    )?;
    fs::write(out.join("LICENSE"), include_str!("../../../LICENSE"))?;
    Ok(counts)
}

/// Body height of a document's writing, from its text lines: the median
/// height of single-stroke lowercase letters without ascenders.
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn opts(
        seed: u64,
        counts: [usize; 3],
        population: Option<&Path>,
        render: &[&str],
        jobs: usize,
    ) -> Options {
        Options {
            seed,
            counts,
            population: population.map(Path::to_path_buf),
            render: render.iter().map(|s| s.to_string()).collect(),
            jobs,
            ..Options::default()
        }
    }

    fn tmp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("inksynth-documents-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn population_writers_stay_in_their_group_split() {
        // Three copies of the synthetic group: one group per split.
        let mut v = crate::population::tests::synthetic_population();
        let group = v["groups"][0].clone();
        let n = group["writers"].as_u64().unwrap();
        v["groups"] = json!([group.clone(), group.clone(), group]);
        v["writers"] = json!(3 * n);
        let dir = tmp("population");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("population.json");
        fs::write(&path, v.to_string()).unwrap();
        let out = dir.join("out");
        generate(&out, &opts(3, [8, 6, 6], Some(&path), &[], 2)).unwrap();
        let mut sources = BTreeSet::new();
        for (split, name) in SPLITS.iter().enumerate() {
            let index = fs::read_to_string(out.join(name).join("index.jsonl")).unwrap();
            for line in index.lines() {
                let row: Value = serde_json::from_str(line).unwrap();
                let truth: DocumentTruth = serde_json::from_slice(
                    &fs::read(out.join(row["truth"].as_str().unwrap())).unwrap(),
                )
                .unwrap();
                sources.insert(truth.writer.source.clone());
                if let Some(g) = truth.writer.group {
                    assert_eq!(group_split(g, 3), split, "{}", truth.id);
                }
            }
        }
        assert!(sources.contains("population") && sources.contains("engine"));
        // Fewer than three groups cannot give every split its own writers.
        v["groups"] = json!([v["groups"][0]]);
        v["writers"] = json!(n);
        fs::write(&path, v.to_string()).unwrap();
        assert!(generate(&dir.join("one"), &opts(3, [1, 1, 1], Some(&path), &[], 1)).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn splits_are_disjoint_by_hand_group_template_and_seed() {
        let hands: Vec<BTreeSet<_>> = (0..3)
            .map(|s| split_hands(s).into_iter().map(|h| h.name()).collect())
            .collect();
        assert!(
            hands[0].is_disjoint(&hands[1])
                && hands[0].is_disjoint(&hands[2])
                && hands[1].is_disjoint(&hands[2])
        );
        assert_eq!(
            hands.iter().map(BTreeSet::len).sum::<usize>(),
            FrenchHand::ALL.len()
        );
        let templates: Vec<BTreeSet<_>> = (0..3)
            .map(|s| split_templates(s).into_iter().map(|t| t.id).collect())
            .collect();
        assert!(
            templates[0].is_disjoint(&templates[1])
                && templates[1].is_disjoint(&templates[2])
                && templates[0].is_disjoint(&templates[2])
        );
        assert!(templates.iter().all(|t| !t.is_empty()));
        assert!(
            document_seed(DEFAULT_SEED, 0, SEED_BLOCK as usize - 1)
                < document_seed(DEFAULT_SEED, 1, 0)
        );
        assert!(
            document_seed(DEFAULT_SEED, 2, SEED_BLOCK as usize - 1)
                < document_seed(DEFAULT_SEED + 1, 0, 0)
        );
        assert_eq!(
            (0..3).map(|g| group_split(g, 3)).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        assert_eq!(
            (0..6).map(|g| group_split(g, 6)).collect::<Vec<_>>(),
            [0, 0, 0, 0, 1, 2]
        );
        // pages-v1 is untouched: its test hands stay the documents' test hands.
        assert_eq!(TEST_HANDS, crate::pages::TEST_HANDS);
    }

    #[test]
    fn documents_are_deterministic_valid_and_cover_every_content() {
        let (a, b) = (tmp("a"), tmp("b"));
        generate(&a, &opts(7, [24, 8, 8], None, &["train"], 1)).unwrap();
        generate(&b, &opts(7, [24, 8, 8], None, &["train"], 3)).unwrap();
        let mut all = Vec::new();
        for split in SPLITS {
            let index = fs::read_to_string(a.join(split).join("index.jsonl")).unwrap();
            assert_eq!(
                index,
                fs::read_to_string(b.join(split).join("index.jsonl")).unwrap()
            );
            for row in index.lines() {
                let row: Value = serde_json::from_str(row).unwrap();
                let truth: DocumentTruth = serde_json::from_str(
                    &fs::read_to_string(a.join(row["truth"].as_str().unwrap())).unwrap(),
                )
                .unwrap();
                truth.validate().unwrap();
                let doc = inkcommons_inkml::read(
                    &fs::read_to_string(a.join(row["inkml"].as_str().unwrap())).unwrap(),
                )
                .unwrap();
                assert_eq!(doc.ink.strokes.len(), truth.classes.len());
                assert_eq!(row.get("images").is_some(), split == "train");
                if split == "train" {
                    let lines = row["images"]["lines"].as_array().unwrap();
                    assert_eq!(lines.len(), truth.lines.len());
                    for (l, line) in lines.iter().zip(&truth.lines) {
                        let png = fs::read(a.join(l["image"].as_str().unwrap())).unwrap();
                        assert_eq!(l["image_sha256"], hex::encode(Sha256::digest(&png)));
                        let text =
                            fs::read_to_string(a.join(l["inkml"].as_str().unwrap())).unwrap();
                        assert_eq!(l["inkml_sha256"], sha256(&text));
                        // The line ink holds at least the line's words.
                        let ink = inkcommons_inkml::read(&text).unwrap().ink;
                        assert!(ink.strokes.len() >= line.words.concat().len());
                    }
                }
                all.push(truth);
            }
        }
        let regions: BTreeSet<_> = all
            .iter()
            .flat_map(|t| t.regions.iter().map(|r| r.kind.clone()))
            .collect();
        for kind in [
            "heading",
            "paragraph",
            "list",
            "display-formula",
            "system",
            "table",
            "margin-note",
            "diagram",
        ] {
            assert!(regions.contains(kind), "{kind}");
        }
        let math: BTreeSet<_> = all
            .iter()
            .flat_map(|t| t.math.iter().map(|m| m.kind.clone()))
            .collect();
        assert_eq!(math.len(), 3, "{math:?}");
        let drawings: BTreeSet<_> = all
            .iter()
            .flat_map(|t| t.drawings.iter().map(|d| d.kind.clone()))
            .collect();
        for kind in ["underline", "crossing-out", "arrow", "table-rules"] {
            assert!(drawings.contains(kind), "{kind}");
        }
        assert!(all.iter().any(|t| t.marks.iter().any(|m| m.delayed)));
        assert_eq!(
            all.iter()
                .map(|t| t.language.as_str())
                .collect::<BTreeSet<_>>()
                .len(),
            2
        );
        for t in &all {
            let s = SPLITS.iter().position(|s| *s == t.split).unwrap();
            assert!(split_templates(s).iter().any(|x| x.id == t.template));
            assert!(split_hands(s).iter().any(|h| h.name() == t.writer.hand));
            assert!(t
                .math
                .iter()
                .all(|m| !inkcommons_eval::heldout::math_formulas()
                    .contains(&inkcommons_eval::heldout::key(&m.latex))));
            if t.split == "train" {
                assert!(t
                    .lines
                    .iter()
                    .filter(|l| l.role == "paragraph")
                    .all(|l| inkcommons_eval::heldout::place(&l.text).is_none()));
            }
        }
        assert!(
            generate(&a, &opts(7, [1, 1, 1], None, &[], 1)).is_err(),
            "never writes into an existing directory"
        );
        fs::remove_dir_all(a).unwrap();
        fs::remove_dir_all(b).unwrap();
    }

    #[test]
    fn rich_systems_have_fractions_and_varied_orders() {
        let out = tmp("rich");
        let o = Options {
            rich_systems: true,
            ..opts(11, [60, 0, 0], None, &[], 2)
        };
        generate(&out, &o).unwrap();
        let manifest: Value =
            serde_json::from_str(&fs::read_to_string(out.join("manifest.json")).unwrap()).unwrap();
        assert!(manifest["inputs"]["rich_systems"].is_string());
        let index = fs::read_to_string(out.join("train").join("index.jsonl")).unwrap();
        let (mut fraction, mut three, mut brace_last, mut bottom_up, mut systems) = (0, 0, 0, 0, 0);
        for row in index.lines() {
            let row: Value = serde_json::from_str(row).unwrap();
            let truth: DocumentTruth = serde_json::from_str(
                &fs::read_to_string(out.join(row["truth"].as_str().unwrap())).unwrap(),
            )
            .unwrap();
            truth.validate().unwrap();
            for m in truth.math.iter().filter(|m| m.kind == "system") {
                systems += 1;
                let rows = m.latex.matches("\\\\").count() + 1;
                three += usize::from(rows == 3);
                fraction += usize::from(m.latex.contains("\\frac"));
                let brace = *m
                    .strokes
                    .iter()
                    .find(|&&s| truth.kinds[s as usize] == "brace")
                    .unwrap();
                brace_last += usize::from(m.strokes.iter().all(|&s| s <= brace));
                // Bottom up: the first row stroke is lower than the last one.
                let doc = inkcommons_inkml::read(
                    &fs::read_to_string(out.join(row["inkml"].as_str().unwrap())).unwrap(),
                )
                .unwrap();
                let y = |s: u32| doc.ink.strokes[s as usize].points[0].y;
                let ink: Vec<u32> = m.strokes.iter().copied().filter(|&s| s != brace).collect();
                bottom_up += usize::from(y(ink[0]) > y(*ink.last().unwrap()));
            }
        }
        assert!(systems >= 8, "{systems} systems");
        for (what, n) in [
            ("fraction", fraction),
            ("three rows", three),
            ("brace last", brace_last),
            ("bottom up", bottom_up),
        ] {
            assert!(n > 0 && n < systems, "{what}: {n} of {systems}");
        }
        fs::remove_dir_all(out).unwrap();
    }
}
