//! `inksynth math`: synthetic handwritten maths pages. Each line is a region
//! of the `inkcommons-math` InkML annotation with its reference label graph.

use crate::config::{check_bounds, Augmentation, Bounds, Writer};
use crate::formula::{self, Grammar, Limits};
use crate::{assignments, augment, embedded_list, engine_commit, sha256, Result, TEXTS};
use fastrand::Rng;
use inkcommons_cursive::{
    layout_formula, layout_french_hand, Ductus, FormulaNode, FormulaOptions, FrenchHand,
    FrenchStyle, PenPoint,
};
use inkcommons_eval::texts::{self, Source};
use inkcommons_math::{latex, LabelGraph, Node, Relation, Row};
use inkcommons_recognizer::math::{
    MathAnnotation, MathRegion, MathRelation, MathTruth, MathTruthSymbol,
};
use inkcommons_recognizer::{Ink, InkRange, Point, Stroke};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

pub const DEFAULT: &str = include_str!("../../../data/synth/math.toml");
const USAGE: &str =
    "inksynth math --out data/generated/<name> [--config FILE] [--seed N] [--limit N]";
const SPLITS: [&str; 3] = ["train", "valid", "test"];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MathConfig {
    pub samples: usize,
    pub shard_size: usize,
    pub seed: u64,
    pub split_seed: u64,
    pub writers_per_hand: usize,
    pub formula: FormulaConfig,
    pub page: PageConfig,
    pub writer: Writer<Bounds>,
    pub augmentation: Augmentation<Bounds>,
    /// M8.11 realism variations of each formula line, see `realism.rs`.
    /// Absent (the default) draws nothing, so earlier corpora are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub realism: Option<crate::realism::Realism>,
    /// M8.12 writing-order variations of formula lines, see `order.rs`.
    /// Absent (the default) draws nothing, so earlier corpora are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<crate::order::Order>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FormulaConfig {
    pub max_depth: usize,
    pub max_symbols: usize,
    /// Size of scripts and limits relative to their base.
    pub script_scale: Bounds,
    /// M8.11b: relative weight of each template (see `formula.rs`); templates
    /// not listed weigh 1. Absent (the default) draws templates uniformly,
    /// as before, so earlier corpora are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_weights: Option<BTreeMap<String, f64>>,
    /// M8.11e: the page grammar, `inksynth-math-1` (the default) or
    /// `inksynth-math-2` (more templates, held-out formulas refused).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grammar: Option<String>,
    /// M8.11e: probability that a page writes every function name
    /// (`\sin`, `\cos`, `\tan`, `\ln`, `\log`, `\exp`) letter by letter, as
    /// separate letters close together, instead of one joined word. The
    /// letters stay one symbol in the truth. 0 (the default) draws nothing,
    /// so earlier corpora are unchanged.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub function_letters: f64,
    /// M8.12: probability that a page writes ε as `\varepsilon` (ε), and
    /// separately φ as `\varphi` (φ), instead of the engine's ϵ and ϕ. One
    /// form per symbol on a page; the truth is `\epsilon` and `\phi` either
    /// way. 0 (the default) draws nothing, so earlier corpora are unchanged.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub variant_forms: f64,
    /// M8.17: probability that a page other than a physics page writes every
    /// letter `x` as `z`, so that z is not too rare to learn. 0 (the default)
    /// draws nothing, so earlier corpora are unchanged.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub x_as_z: f64,
    /// M8.17b: probability that a page other than a physics page redraws
    /// every letter `x` as a crossed x, two slightly bowed diagonals over the
    /// box of the engine's round x (one form per symbol on a page), so that a
    /// reader keeps a crossed x apart from `X` and `\times`. 0 (the default)
    /// draws nothing, so earlier corpora are unchanged.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub crossed_x: f64,
    /// M8.18: probability that a page writes every `t` with a joined bar,
    /// the stem and bar in one stroke, a common school form (the engine's
    /// `joined_t`; one form per symbol on a page). 0 (the default) draws
    /// nothing, so earlier corpora are unchanged.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub t_joined: f64,
    /// M8.18: probability that a page is a page of parametric rows
    /// `v(p) = …` (`p` is t or s, one row a fraction) in place of a template
    /// of the grammar; such a page records the template `parametric`. A
    /// share, not a `template_weights` entry, so that the template draw of
    /// every grammar is unchanged. 0 (the default) draws nothing, so earlier
    /// corpora are unchanged.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub parametric: f64,
}

impl FormulaConfig {
    /// The page grammar; checked by [`MathConfig::validate`].
    pub fn grammar(&self) -> Grammar {
        self.grammar
            .as_deref()
            .map_or(Grammar::One, |g| Grammar::from_name(g).expect("validated"))
    }

    /// One weight per template, in sampling order, or `None` for uniform.
    pub fn weights(&self) -> Option<Vec<f64>> {
        let w = self.template_weights.as_ref()?;
        Some(
            formula::template_names(self.grammar())
                .map(|name| w.get(name).copied().unwrap_or(1.0))
                .collect(),
        )
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PageConfig {
    /// Space between two lines, in writer sizes.
    pub line_gap: Bounds,
    /// Largest left indent of a line, in writer sizes.
    pub indent: f64,
    /// Pause before each new line, in milliseconds.
    pub pause_ms: Bounds,
    /// Probability that a maths page uses ornate capitals. Physics pages
    /// always use plain capitals.
    pub ornate_capitals: f64,
    /// Extra space before a unit, in writer sizes.
    pub unit_space: Bounds,
    /// Probability that a template line is replaced by a line of prose from
    /// the text register, in one language per page, written by the same hand.
    /// Text lines belong to no maths region. 0 (the default) draws nothing,
    /// so corpora without text lines are unchanged; 1 gives text pages.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub text_lines: f64,
}

fn is_zero(x: &f64) -> bool {
    *x == 0.
}

impl MathConfig {
    pub fn validate(&self) -> std::result::Result<(), String> {
        let f = &self.formula;
        let [lo, hi] = f.script_scale;
        let p = &self.page;
        if self.samples == 0
            || self.shard_size == 0
            || self.writers_per_hand == 0
            || !(1..=8).contains(&f.max_depth)
            || !(1..=512).contains(&f.max_symbols)
            || !(0.4 <= lo && lo <= hi && hi <= 1.0)
            || !(0.0 <= p.line_gap[0] && p.line_gap[0] <= p.line_gap[1] && p.line_gap[1] <= 4.0)
            || !(0.0..=8.0).contains(&p.indent)
            || !(0.0..=1.0).contains(&p.ornate_capitals)
            || !(0.0..=1.0).contains(&p.text_lines)
            || !(0.0 <= p.unit_space[0]
                && p.unit_space[0] <= p.unit_space[1]
                && p.unit_space[1] <= 2.0)
            || !(0.0 <= p.pause_ms[0]
                && p.pause_ms[0] <= p.pause_ms[1]
                && p.pause_ms[1] <= 10_000.0)
        {
            return Err(
                "need positive counts, max_depth 1..=8, max_symbols 1..=512, script_scale within [0.4, 1], line_gap within [0, 4], indent within [0, 8], pause_ms within [0, 10000], ornate_capitals and text_lines within [0, 1] and unit_space within [0, 2]"
                    .into(),
            );
        }
        if f.grammar
            .as_deref()
            .is_some_and(|g| Grammar::from_name(g).is_none())
        {
            return Err(
                "grammar must be inksynth-math-1, inksynth-math-2 or inksynth-math-3".into(),
            );
        }
        if !(0.0..=1.0).contains(&f.variant_forms) {
            return Err("variant_forms must be within [0, 1]".into());
        }
        if !(0.0..=1.0).contains(&f.function_letters) {
            return Err("function_letters must be within [0, 1]".into());
        }
        if !(0.0..=1.0).contains(&f.x_as_z) {
            return Err("x_as_z must be within [0, 1]".into());
        }
        if !(0.0..=1.0).contains(&f.crossed_x) {
            return Err("crossed_x must be within [0, 1]".into());
        }
        if !(0.0..=1.0).contains(&f.t_joined) {
            return Err("t_joined must be within [0, 1]".into());
        }
        if !(0.0..=1.0).contains(&f.parametric) {
            return Err("parametric must be within [0, 1]".into());
        }
        if let Some(w) = &f.template_weights {
            if let Some(name) = w
                .keys()
                .find(|k| !formula::template_names(f.grammar()).any(|t| t == *k))
            {
                return Err(format!("unknown template {name} in template_weights"));
            }
            let weights = f.weights().expect("present");
            if weights.iter().any(|x| !(x.is_finite() && *x >= 0.0))
                || weights.iter().sum::<f64>() <= 0.0
            {
                return Err(
                    "template_weights must be finite, non-negative, with a positive sum".into(),
                );
            }
        }
        if let Some(r) = &self.realism {
            r.validate()?;
        }
        if let Some(o) = &self.order {
            o.validate()?;
        }
        check_bounds(&self.writer, &self.augmentation)
    }
}

/// Split of a page from the canonical LaTeX of its lines joined by newlines,
/// so that a page never appears in two splits: 0 train (80%), 1 valid, 2 test.
pub fn split_of(latex: &str, split_seed: u64) -> usize {
    let mut hash = Sha256::new();
    hash.update(split_seed.to_le_bytes());
    hash.update(latex.as_bytes());
    let digest = hash.finalize();
    let bucket = u64::from_le_bytes(digest[..8].try_into().expect("eight bytes")) % 10;
    match bucket {
        0..=7 => 0,
        8 => 1,
        _ => 2,
    }
}

/// Function names that a page may write letter by letter (M8.11e), and
/// `\arg` (vocabulary v2, amendment 1).
const FUNCTIONS: &[&str] = &[
    "\\sin", "\\cos", "\\tan", "\\ln", "\\log", "\\exp", "\\arcsin", "\\arccos", "\\arctan",
    "\\arg",
];

/// How a page writes some symbols. The truth is the same either way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Forms {
    /// Function names written letter by letter (M8.11e).
    pub letters: bool,
    /// ε written as `\varepsilon` (the engine draws `\epsilon` as ϵ).
    pub varepsilon: bool,
    /// φ written as `\varphi` (the engine draws `\phi` as ϕ).
    pub varphi: bool,
}

/// The engine's label for a vocabulary symbol on a page.
fn engine_label(label: &'static str, forms: Forms) -> &'static str {
    match label {
        "\\epsilon" if forms.varepsilon => "\\varepsilon",
        "\\phi" if forms.varphi => "\\varphi",
        "\\not\\ni" => "\\notni",
        // Amendment 1: the engine names the asterisk `\ast`, and has no
        // `\arg` function label: it writes the word `arg` in the cursive
        // hand, spaced as a word rather than as a function name.
        "*" => "\\ast",
        "\\arg" => "\\text{arg}",
        other => other,
    }
}

/// Whether the engine's truth label `got` is the vocabulary symbol
/// `expected`. The engine labels one arrow `\vec`, writes `\notni`, `\ast` and
/// `\text{arg}`, and
/// folds the variant Greek forms onto their letter (v1 aliases, and the
/// v2 classes ϑ ϖ ϱ ς, which keep their own class here).
fn same_symbol(expected: &str, got: &str) -> bool {
    let got = match got {
        "\\vec" => "\\overrightarrow",
        "\\notni" => "\\not\\ni",
        "\\ast" => "*",
        "\\text{arg}" => "\\arg",
        "\\varepsilon" => "\\epsilon",
        "\\varphi" => "\\phi",
        other => other,
    };
    expected == got
        || matches!(
            (expected, got),
            ("\\vartheta", "\\theta")
                | ("\\varpi", "\\pi")
                | ("\\varrho", "\\rho")
                | ("\\varsigma", "\\sigma")
        )
}

/// Engine symbols written for a symbol of the layout graph: the letters of a
/// function name when `letters`, else one.
fn engine_symbols(label: &str, letters: bool) -> usize {
    if letters && FUNCTIONS.contains(&label) {
        label.len() - 1
    } else {
        1
    }
}

/// The engine's tree for a layout tree.
pub fn engine_row(row: &Row) -> Vec<FormulaNode> {
    engine_row_with(row, Forms::default())
}

/// The engine's tree for a layout tree. With `letters`, each function name
/// becomes its plain letters, the scripts on the last one, so that the
/// engine writes them as separate letters.
fn engine_row_with(row: &Row, forms: Forms) -> Vec<FormulaNode> {
    let letters = forms.letters;
    let opt = |row: &Option<Row>| row.as_ref().map(|r| engine_row_with(r, forms));
    row.0
        .iter()
        .flat_map(|node| match node {
            Node::Symbol {
                symbol, scripts, ..
            } => {
                let label = symbol.latex();
                if engine_symbols(label, letters) > 1 {
                    let names: Vec<char> = label[1..].chars().collect();
                    let last = names.len() - 1;
                    names
                        .iter()
                        .enumerate()
                        .map(|(i, c)| FormulaNode::Symbol {
                            label: c.to_string(),
                            sub: if i == last { opt(&scripts.sub) } else { None },
                            sup: if i == last { opt(&scripts.sup) } else { None },
                        })
                        .collect()
                } else {
                    vec![FormulaNode::Symbol {
                        label: engine_label(label, forms).to_string(),
                        sub: opt(&scripts.sub),
                        sup: opt(&scripts.sup),
                    }]
                }
            }
            Node::Fraction {
                numerator,
                denominator,
                ..
            } => vec![FormulaNode::Fraction {
                numerator: engine_row_with(numerator, forms),
                denominator: engine_row_with(denominator, forms),
            }],
            Node::Root {
                index,
                radicand,
                scripts,
                ..
            } => vec![FormulaNode::Root {
                index: opt(index),
                radicand: engine_row_with(radicand, forms),
                sub: opt(&scripts.sub),
                sup: opt(&scripts.sup),
            }],
            Node::Decorated {
                decoration,
                body,
                scripts,
                ..
            } => vec![FormulaNode::Accent {
                // The canonical spelling: `\vec` over one symbol.
                label: if decoration.latex() == "\\overrightarrow" && body.symbol_count() == 1 {
                    "\\vec".to_string()
                } else {
                    decoration.latex().to_string()
                },
                body: engine_row_with(body, forms),
                sub: opt(&scripts.sub),
                sup: opt(&scripts.sup),
            }],
        })
        .collect()
}

/// Strokes of a page and, for each stroke, its line and symbol.
fn strokes(lines: &[Line]) -> Result<(Ink, Vec<(usize, usize)>)> {
    let mut ink = Ink::default();
    let mut owners: Vec<(usize, usize)> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        for (k, p) in line.points.iter().enumerate() {
            let owner = (i, p.letter as usize);
            if p.pen_down == 0 || k == 0 {
                ink.strokes.push(Stroke::default());
                owners.push(owner);
            }
            if owners.last() != Some(&owner) {
                return Err("a stroke spans two symbols".into());
            }
            ink.strokes
                .last_mut()
                .expect("a stroke")
                .points
                .push(Point {
                    x: p.x as f32,
                    y: p.y as f32,
                    t: Some(p.time_ms as f32),
                    pressure: Some(p.pressure as f32),
                });
        }
    }
    Ok((ink, owners))
}

/// The reference graph of line `line`: symbols own whole strokes. Ink ranges
/// number strokes within the region, in page order.
fn truth(
    graph: &LabelGraph,
    ink: &Ink,
    owners: &[(usize, usize)],
    line: usize,
) -> Result<MathTruth> {
    let mut symbols: Vec<MathTruthSymbol> = graph
        .symbols
        .iter()
        .map(|s| MathTruthSymbol {
            label: s.symbol.latex().to_string(),
            ink: Vec::new(),
        })
        .collect();
    let own = owners
        .iter()
        .zip(&ink.strokes)
        .filter(|((l, _), _)| *l == line);
    for (stroke, (&(_, owner), points)) in own.enumerate() {
        symbols
            .get_mut(owner)
            .ok_or("unknown symbol")?
            .ink
            .push(InkRange {
                stroke: stroke as u32,
                start: 0,
                end: points.points.len() as u32,
            });
    }
    Ok(MathTruth {
        symbols,
        relations: graph
            .edges
            .iter()
            .map(|e| MathRelation {
                parent: e.parent as u32,
                child: e.child as u32,
                relation: e.relation,
            })
            .collect(),
        latex: graph.canonical_latex()?,
    })
}

pub struct Sample {
    pub xml: String,
    pub split: usize,
    pub hand: FrenchHand,
    pub writer: String,
    pub template: &'static str,
    pub latex: Vec<String>,
    pub text_lines: usize,
    pub symbols: Vec<&'static str>,
    pub strokes: usize,
}

/// M8.17b: redraw every letter `x` of a line as a crossed x, two slightly
/// bowed diagonals over the box of the round x, in its time span, at its
/// mean pressure. Each diagonal bows by 3 to 8 % of the box diagonal to a
/// random side, its ends move by up to 5 % of the box, and either diagonal
/// may come first. A symbol whose points are not contiguous is left as is.
fn cross_every_x(points: &mut Vec<PenPoint>, graph: &LabelGraph, rng: &mut Rng) {
    const N: usize = 12;
    let targets: Vec<u32> = graph
        .symbols
        .iter()
        .enumerate()
        .filter(|(_, s)| s.symbol.latex() == "x")
        .map(|(k, _)| k as u32)
        .collect();
    for k in targets {
        let Some(start) = points.iter().position(|p| p.letter == k) else {
            continue;
        };
        let end = start + points[start..].iter().take_while(|p| p.letter == k).count();
        if points[end..].iter().any(|p| p.letter == k) {
            continue;
        }
        let own = &points[start..end];
        let (x0, x1, y0, y1) = own.iter().fold(
            (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
            |(a, b, c, d), p| (a.min(p.x), b.max(p.x), c.min(p.y), d.max(p.y)),
        );
        let (w, h) = (x1 - x0, y1 - y0);
        if w <= 0. || h <= 0. {
            continue;
        }
        let (t0, t1) = (own[0].time_ms, own[own.len() - 1].time_ms);
        let pressure = own.iter().map(|p| p.pressure).sum::<f64>() / own.len() as f64;
        let mut jitter = |v: f64, size: f64| v + (rng.f64() - 0.5) * 0.1 * size;
        let falling = [
            (jitter(x0, w), jitter(y0, h)),
            (jitter(x1, w), jitter(y1, h)),
        ];
        let rising = [
            (jitter(x1, w), jitter(y0, h)),
            (jitter(x0, w), jitter(y1, h)),
        ];
        let mut order = [falling, rising];
        if rng.bool() {
            order.swap(0, 1);
        }
        let span = (t1 - t0).max(1.);
        let mut new = Vec::with_capacity(2 * N);
        for (i, [a, b]) in order.into_iter().enumerate() {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = dx.hypot(dy);
            let bow = (0.03 + 0.05 * rng.f64()) * len * if rng.bool() { 1. } else { -1. };
            let (nx, ny) = (-dy / len, dx / len);
            for j in 0..N {
                let t = j as f64 / (N - 1) as f64;
                let lift = bow * 4. * t * (1. - t);
                new.push(PenPoint {
                    x: a.0 + dx * t + nx * lift,
                    y: a.1 + dy * t + ny * lift,
                    pressure,
                    // The first diagonal over the first 45 % of the span,
                    // the second over the last 45 %, a lift in between.
                    time_ms: t0 + span * (0.55 * i as f64 + 0.45 * t),
                    letter: k,
                    pen_down: u8::from(j > 0),
                });
            }
        }
        points.splice(start..end, new);
    }
}

/// One written line: its points and its graph.
struct Line {
    points: Vec<PenPoint>,
    graph: LabelGraph,
    latex: String,
    seed: u64,
    variants: Vec<u8>,
    /// Habit key of each symbol: its label, or `\frac` for a fraction bar,
    /// as the engine keys its habits.
    habits: Vec<String>,
    /// A line of prose instead of a formula: its text and language. The graph
    /// is then empty and every point belongs to symbol 0.
    text: Option<(String, String)>,
}

/// Lay out one line of prose with the page's pen and hand.
fn text_line(text: &str, language: &str, seed: u64, options: &FormulaOptions) -> Result<Line> {
    let mut points = layout_french_hand(
        text,
        seed,
        &options.pen,
        &FrenchStyle::default(),
        options.hand,
    )
    .map_err(|e| format!("{text:?}: {e:?}"))?;
    for p in &mut points {
        p.letter = 0;
    }
    Ok(Line {
        points,
        graph: LabelGraph {
            symbols: Vec::new(),
            edges: Vec::new(),
        },
        latex: String::new(),
        seed,
        variants: Vec::new(),
        habits: Vec::new(),
        text: Some((text.to_owned(), language.to_owned())),
    })
}

/// Lay out one line and check that the engine numbers symbols and relations
/// as the layout graph does. With `letters`, function names are written as
/// separate letters (see [`engine_row_with`]), moved close to each other, and
/// mapped back to one symbol of the graph.
fn line(row: &Row, seed: u64, options: &FormulaOptions, forms: Forms) -> Result<Line> {
    let letters = forms.letters;
    let graph = LabelGraph::from_tree(row);
    let latex = latex::canonical(row);
    let mut gesture = layout_formula(&engine_row_with(row, forms), seed, options)
        .map_err(|e| format!("{latex}: {e:?}"))?;
    // The graph symbol of each engine symbol: engine symbols are numbered in
    // reading order, the letters of a name one after the other.
    let mut owner = Vec::new();
    let mut expected = Vec::new();
    for (i, s) in graph.symbols.iter().enumerate() {
        let label = s.symbol.latex();
        let n = engine_symbols(label, letters);
        owner.extend(std::iter::repeat_n(i, n));
        if n > 1 {
            expected.extend(label[1..].chars().map(|c| c.to_string()));
        } else {
            expected.push(label.to_string());
        }
    }
    let labels: Vec<&str> = gesture.symbols.iter().map(|s| s.label.as_str()).collect();
    let mut edges: Vec<_> = gesture
        .edges
        .iter()
        .filter_map(|e| {
            let (p, c) = (
                *owner.get(e.parent as usize)?,
                *owner.get(e.child as usize)?,
            );
            (p != c).then_some((p, c, e.relation.name()))
        })
        .collect();
    let mut expected_edges: Vec<_> = graph
        .edges
        .iter()
        .map(|e| (e.parent, e.child, e.relation.name()))
        .collect();
    // Letters written out can number the edges in another order.
    edges.sort_unstable();
    expected_edges.sort_unstable();
    let same_labels = labels.len() == expected.len()
        && labels
            .iter()
            .zip(&expected)
            .all(|(got, e)| same_symbol(e, got));
    if !same_labels || edges != expected_edges {
        return Err(format!("{latex}: engine symbols differ from the layout graph").into());
    }
    if letters {
        close_letters(&mut gesture.points, &owner, seed);
    }
    let mut variants = vec![0; graph.symbols.len()];
    for (k, s) in gesture.symbols.iter().enumerate().rev() {
        variants[owner[k]] = s.variant;
    }
    for p in &mut gesture.points {
        p.letter = owner[p.letter as usize] as u32;
    }
    let habits = graph
        .symbols
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let bar = s.symbol.latex() == "-"
                && graph
                    .edges
                    .iter()
                    .any(|e| e.parent == i && e.relation == Relation::Above);
            if bar { "\\frac" } else { s.symbol.latex() }.to_string()
        })
        .collect();
    Ok(Line {
        habits,
        variants,
        points: gesture.points,
        graph,
        latex,
        seed,
        text: None,
    })
}

/// One formula line for `inksynth pages`: the pen points, each with its graph
/// symbol in `letter`, and the canonical LaTeX.
pub(crate) fn formula_line(
    row: &Row,
    seed: u64,
    options: &FormulaOptions,
) -> Result<(Vec<PenPoint>, String)> {
    let l = line(row, seed, options, Forms::default())?;
    Ok((l.points, l.latex))
}

/// Move the letters of each written-out function name towards its last
/// letter, so that they read as one word: each gap between letters becomes
/// 5 to 25 % of the name's height (drawn once per line), if it was wider.
/// `owner` maps engine symbols, which the points still carry, to graph
/// symbols.
fn close_letters(points: &mut [PenPoint], owner: &[usize], seed: u64) {
    let mut rng = Rng::with_seed(seed ^ 0x4c45_5454_4552_5300);
    let gap = 0.05 + 0.2 * rng.f64();
    let mut k = 0;
    while k < owner.len() {
        let end = (k..owner.len())
            .take_while(|&j| owner[j] == owner[k])
            .last()
            .expect("k itself");
        if end > k {
            let box_of = |points: &[PenPoint], j: usize| {
                points.iter().filter(|p| p.letter as usize == j).fold(
                    (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
                    |(a, b, c, d), p| (a.min(p.x), b.max(p.x), c.min(p.y), d.max(p.y)),
                )
            };
            let (top, bottom) = (k..=end)
                .map(|j| box_of(points, j))
                .fold((f64::MAX, f64::MIN), |(t, b), (_, _, c, d)| {
                    (t.min(c), b.max(d))
                });
            let space = gap * (bottom - top);
            for j in (k..end).rev() {
                let (_, right, _, _) = box_of(points, j);
                let (next_left, _, _, _) = box_of(points, j + 1);
                let dx = next_left - space - right;
                if dx > 0.0 {
                    for p in points.iter_mut().filter(|p| p.letter as usize == j) {
                        p.x += dx;
                    }
                }
            }
        }
        k = end + 1;
    }
}

/// Seeds tried per line to keep the page's habits.
const HABIT_TRIES: usize = 256;

/// Lay out a line whose variants agree with the lines above: a writer keeps
/// one form per symbol on a page. Draw line seeds until the variants agree, or
/// keep the seed with the fewest disagreements. Then record the new habits.
fn consistent(
    row: &Row,
    options: &FormulaOptions,
    forms: Forms,
    habits: &mut HashMap<String, u8>,
    rng: &mut Rng,
) -> Result<Line> {
    let mut best: Option<(usize, Line)> = None;
    for _ in 0..HABIT_TRIES {
        let line = line(row, rng.u64(..), options, forms)?;
        let misses = line
            .habits
            .iter()
            .zip(&line.variants)
            .filter(|(key, v)| habits.get(*key).is_some_and(|h| h != *v))
            .count();
        if best.as_ref().is_none_or(|(m, _)| misses < *m) {
            best = Some((misses, line));
        }
        if misses == 0 {
            break;
        }
    }
    let (_, line) = best.expect("at least one try");
    for (key, &v) in line.habits.iter().zip(&line.variants) {
        habits.entry(key.clone()).or_insert(v);
    }
    Ok(line)
}

/// Write one page, one line under the other. `hands[split]` lists the hands
/// of each split.
pub fn sample(
    cfg: &MathConfig,
    hands: &[Vec<FrenchHand>; 3],
    sources: &[Source],
    rng: &mut Rng,
) -> Result<Sample> {
    let limits = Limits {
        max_depth: cfg.formula.max_depth,
        max_symbols: cfg.formula.max_symbols,
    };
    let grammar = cfg.formula.grammar();
    let page = formula::sample_parametric(
        rng,
        limits,
        cfg.formula.weights().as_deref(),
        grammar,
        cfg.formula.x_as_z,
        cfg.formula.parametric,
    );
    let texts: Vec<String> = page.lines.iter().map(latex::canonical).collect();
    let split = split_of(&texts.join("\n"), cfg.split_seed);
    let hand = hands[split][rng.usize(..hands[split].len())];
    // As for text: a separate, reproducible pool of writers per hand.
    let mut pool_rng = Rng::with_seed(cfg.seed.wrapping_add(hand as u64));
    let writer_seed = pool_rng
        .u64(..)
        .wrapping_add(rng.u64(0..cfg.writers_per_hand as u64));
    let writer = cfg.writer.draw(writer_seed);
    let [lo, hi] = cfg.formula.script_scale;
    let script_scale = lo + rng.f64() * (hi - lo);
    let ornate_capitals = rng.f64() < cfg.page.ornate_capitals && page.template != "physics";
    // Drawn only when the config asks for it, so that other corpora draw as
    // before.
    let letters = cfg.formula.function_letters > 0. && rng.f64() < cfg.formula.function_letters;
    let variant = cfg.formula.variant_forms;
    let forms = Forms {
        letters,
        varepsilon: variant > 0. && rng.f64() < variant,
        varphi: variant > 0. && rng.f64() < variant,
    };
    // M8.17b: drawn only when the config asks for it, from a stream of its
    // own, so that other corpora draw as before.
    let mut crossed = (cfg.formula.crossed_x > 0.
        && page.template != "physics"
        && rng.f64() < cfg.formula.crossed_x)
        .then(|| Rng::with_seed(rng.u64(..)));
    // M8.18: drawn only when the config asks for it, so that other corpora
    // draw as before.
    let joined_t = cfg.formula.t_joined > 0. && rng.f64() < cfg.formula.t_joined;
    let options = FormulaOptions {
        pen: writer.pen(hand),
        hand,
        ductus: Ductus::Seeded,
        script_scale,
        ornate_capitals,
        joined_t: f64::from(u8::from(joined_t)),
    };
    // One writer, one sitting: the same distortion on every line.
    let aug_seed = rng.u64(..);
    let mut noise = Rng::with_seed(aug_seed);
    // Realism draws from its own stream, so that the rest of the page is the
    // same with or without it.
    let mut realism_rng = Rng::with_seed(aug_seed ^ 0x5245_414c_4953_4d00);
    let mut realistic = Vec::new();
    // Writing order draws from its own stream too: a corpus with `[order]`
    // is the same corpus with some lines written in another order.
    let mut order_rng = Rng::with_seed(aug_seed ^ 0x4f52_4445_5231_3200);
    let mut reordered: Vec<Option<&'static str>> = Vec::new();
    let aug = cfg.augmentation.draw(&mut noise);
    let [glo, ghi] = cfg.page.line_gap;
    let [plo, phi] = cfg.page.pause_ms;
    let (mut top, mut clock) = (0.0, 0.0);
    let mut lines: Vec<Line> = Vec::new();
    let mut habits: HashMap<String, u8> = HashMap::new();
    // Drawn at the first text line only, so that pages without text lines
    // draw exactly as before.
    let mut source: Option<&Source> = None;
    for (row, spaces) in page.lines.iter().zip(&page.spaces) {
        if cfg.page.text_lines > 0. && rng.f64() < cfg.page.text_lines {
            let s = *source.get_or_insert_with(|| &sources[rng.usize(..sources.len())]);
            let pool = &s.splits()[split].1.lines;
            let text = &pool[rng.usize(..pool.len())];
            lines.push(text_line(text, &s.language, rng.u64(..), &options)?);
        } else {
            lines.push(consistent(row, &options, forms, &mut habits, rng)?);
            if let Some(crossed) = crossed.as_mut() {
                let line = lines.last_mut().expect("a line");
                cross_every_x(&mut line.points, &line.graph, crossed);
            }
            // A non-breaking space, as between a value and its unit, moves the
            // symbols after it to the right. Symbols are numbered in reading
            // order, so they are those from the first symbol of the node on.
            for &node in spaces {
                let first = Row(row.0[..node].to_vec()).symbol_count() as u32;
                let [slo, shi] = cfg.page.unit_space;
                let gap = writer.size * (slo + rng.f64() * (shi - slo));
                let line = lines.last_mut().expect("a line");
                for p in line.points.iter_mut().filter(|p| p.letter >= first) {
                    p.x += gap;
                }
            }
            if let Some(r) = &cfg.realism {
                let line = lines.last_mut().expect("a line");
                realistic.push(crate::realism::apply(
                    &mut line.points,
                    &line.graph,
                    r,
                    &mut realism_rng,
                ));
            }
        }
        let line = lines.last_mut().expect("a line");
        line.points = augment::augment(
            std::mem::take(&mut line.points),
            writer.size,
            &aug,
            &mut noise,
        );
        if let (Some(o), None) = (&cfg.order, &line.text) {
            reordered.push(crate::order::apply(
                &mut line.points,
                &line.graph,
                o,
                &mut order_rng,
            ));
        }
        let (min_x, min_y, max_y) = line
            .points
            .iter()
            .fold((f64::MAX, f64::MAX, f64::MIN), |(a, b, c), p| {
                (a.min(p.x), b.min(p.y), c.max(p.y))
            });
        let (start, end) = (line.points[0].time_ms, line.points.last().unwrap().time_ms);
        let indent = cfg.page.indent * writer.size * rng.f64();
        for p in &mut line.points {
            p.x += indent - min_x;
            p.y += top - min_y;
            p.time_ms += clock - start;
        }
        top += max_y - min_y + writer.size * (glo + rng.f64() * (ghi - glo));
        clock += end - start + plo + rng.f64() * (phi - plo);
    }
    let (ink, owners) = strokes(&lines)?;
    let mut annotation = MathAnnotation {
        regions: Vec::new(),
    };
    let mut symbols = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if line.text.is_some() {
            continue;
        }
        annotation.regions.push(MathRegion {
            strokes: (0..owners.len() as u32)
                .filter(|&s| owners[s as usize].0 == i)
                .collect(),
            truth: Some(truth(&line.graph, &ink, &owners, i)?),
            result: None,
        });
        symbols.extend(line.graph.symbols.iter().map(|s| s.symbol.latex()));
    }
    let writer_id = format!("{}-{writer_seed}", hand.name());
    let provenance: Vec<_> = lines
        .iter()
        .map(|l| match &l.text {
            None => json!({"latex": l.latex, "seed": l.seed, "variants": l.variants}),
            Some((text, language)) => json!({"text": text, "language": language, "seed": l.seed}),
        })
        .collect();
    let source = json!({
        "engine": "inkcommons-cursive layout_formula", "grammar": grammar.name(),
        "template": page.template, "hand": hand.name(), "writer": writer_id,
        "writer_seed": writer_seed, "parameters": writer, "script_scale": script_scale,
        "ornate_capitals": ornate_capitals,
        "lines": provenance, "augmentation_seed": aug_seed, "augmentation": aug,
    });
    let mut source = source;
    if cfg.realism.is_some() {
        source["realism_lines"] = json!(realistic);
    }
    if cfg.order.is_some() {
        source["order_lines"] = json!(reordered);
    }
    if cfg.formula.function_letters > 0. {
        source["function_letters"] = json!(letters);
    }
    if cfg.formula.t_joined > 0. {
        source["t_joined"] = json!(joined_t);
    }
    if cfg.formula.variant_forms > 0. {
        source["varepsilon"] = json!(forms.varepsilon);
        source["varphi"] = json!(forms.varphi);
    }
    let xml = inkcommons_inkml::math::write(&ink, &annotation, &[("source", &source.to_string())])?;
    Ok(Sample {
        xml,
        split,
        hand,
        writer: writer_id,
        template: page.template,
        latex: lines
            .iter()
            .filter(|l| l.text.is_none())
            .map(|l| l.latex.clone())
            .collect(),
        text_lines: lines.iter().filter(|l| l.text.is_some()).count(),
        symbols,
        strokes: ink.strokes.len(),
    })
}

/// Parse `inksynth math` arguments and write a corpus.
pub fn main(mut args: impl Iterator<Item = String>) -> Result<()> {
    let (mut out, mut config, mut seed, mut limit) = (None, DEFAULT.to_owned(), None, None);
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(USAGE);
        match flag.as_str() {
            "--out" => out = Some(PathBuf::from(value()?)),
            "--config" => config = fs::read_to_string(value()?)?,
            "--seed" => seed = Some(value()?.parse()?),
            "--limit" => limit = Some(value()?.parse()?),
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => return Err(USAGE.into()),
        }
    }
    let out = out.ok_or(USAGE)?;
    let count = generate(&out, &config, seed, limit)?;
    println!("{count} pages in {}", out.display());
    Ok(())
}

struct Bucket {
    count: usize,
    index: BufWriter<File>,
}

pub fn generate(
    out: &Path,
    config: &str,
    seed: Option<u64>,
    limit: Option<usize>,
) -> Result<usize> {
    let mut cfg: MathConfig = toml::from_str(config)?;
    cfg.validate()?;
    if let Some(seed) = seed {
        cfg.seed = seed;
    }
    let count = limit.unwrap_or(cfg.samples).min(cfg.samples);
    if count == 0 {
        return Err("limit must be positive".into());
    }
    let mut hands: [Vec<FrenchHand>; 3] = Default::default();
    for (hand, split) in assignments(cfg.split_seed) {
        hands[split].push(hand);
    }
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    // Reserve the directory before writing. Never merge with stale shards.
    fs::create_dir(out).map_err(|e| format!("{}: {e}", out.display()))?;
    // Prose for text lines: the embedded register, as for text corpora.
    let register = if cfg.page.text_lines > 0. {
        texts::check_with(TEXTS, embedded_list)
            .map_err(|e| e.join("\n"))?
            .source
    } else {
        Vec::new()
    };
    let mut rng = Rng::with_seed(cfg.seed);
    let mut buckets: BTreeMap<&str, Bucket> = BTreeMap::new();
    let mut symbol_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for id in 0..count {
        let sample = sample(&cfg, &hands, &register, &mut rng)?;
        let split = SPLITS[sample.split];
        let bucket = match buckets.entry(split) {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => {
                fs::create_dir_all(out.join(split))?;
                e.insert(Bucket {
                    count: 0,
                    index: BufWriter::new(File::create(out.join(split).join("index.jsonl"))?),
                })
            }
        };
        let shard = format!("{split}/{:05}", bucket.count / cfg.shard_size);
        if bucket.count % cfg.shard_size == 0 {
            fs::create_dir(out.join(&shard))?;
        }
        let path = format!("{shard}/{id:08}.inkml");
        fs::write(out.join(&path), &sample.xml)?;
        for label in &sample.symbols {
            *symbol_counts.entry(label).or_default() += 1;
        }
        let mut row = json!({
            "path": path, "id": id, "hand": sample.hand.name(), "writer": sample.writer,
            "template": sample.template, "latex": sample.latex, "lines": sample.latex.len(),
            "symbols": sample.symbols.len(), "strokes": sample.strokes,
        });
        if sample.text_lines > 0 {
            row["text_lines"] = json!(sample.text_lines);
        }
        writeln!(bucket.index, "{row}")?;
        bucket.count += 1;
    }
    let mut counts = BTreeMap::new();
    for (split, mut bucket) in buckets {
        bucket.index.flush()?;
        counts.insert(split, bucket.count);
    }
    let split_hands: BTreeMap<&str, Vec<&str>> = SPLITS
        .iter()
        .zip(&hands)
        .map(|(split, hands)| (*split, hands.iter().map(|h| h.name()).collect()))
        .collect();
    let mut sources = vec![json!({"id": "inksynth-math-grammar", "licence": "MIT",
        "note": "Pages come from the templates in crates/synth/src/formula.rs. Every value is computed. No external text."})];
    for s in &register {
        sources.push(json!({"id": s.id, "language": s.language, "licence": s.licence,
            "licence_url": s.licence_url, "note": "Text lines: line prompts of the split, from data/texts.toml"}));
    }
    let manifest = json!({
        "version": 1, "kind": "math", "generator": env!("CARGO_PKG_VERSION"),
        "engine_commit": engine_commit()?, "grammar": cfg.formula.grammar().name(), "vocabulary": cfg.formula.grammar().vocabulary().name(),
        "annotation": inkcommons_inkml::math::TYPE,
        "held_out_formulas": inkcommons_eval::heldout::FORMULA_FILTER,
        "config_sha256": sha256(config), "config": cfg, "samples": count, "counts": counts,
        "hands": split_hands, "symbol_counts": symbol_counts,
        "split_algorithm": "SHA-256 of the little-endian split_seed and the canonical LaTeX of the page lines joined by newlines, first 8 bytes little-endian mod 10: 0-7 train, 8 valid, 9 test. Hands: fastrand shuffle of FrenchHand::ALL with split_seed, 8/1/1, as for text corpora",
        "sources": sources,
    });
    fs::write(out.join("LICENSE"), include_str!("../../../LICENSE"))?;
    fs::write(
        out.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)?,
    )?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vocabulary v2, amendment 1: the engine at the pinned commit draws
    /// every new class (number sets, ℓ, `*` as `\ast`, `\arg` as the word
    /// `arg` or letter by letter), and each maps back to one symbol of the
    /// layout graph.
    #[test]
    fn the_engine_draws_the_classes_of_amendment_one() {
        let options = FormulaOptions::default();
        for source in [
            r"\mathbb{N} \subset \mathbb{Z} \subset \mathbb{D} \subset \mathbb{Q} \subset \mathbb{R} \subset \mathbb{C}",
            r"\forall x \in \mathbb{R} , \exists n \in \mathbb{N} , n > x",
            r"x \in \mathbb{R} _ { + } ^ { * }",
            r"\lim _ { x \to a } f ( x ) = \ell",
            r"\arg ( z ) = \frac { \pi } { 4 }",
            r"z = 2 e ^ { i \arg ( z ) }",
        ] {
            let row = latex::parse(source).unwrap();
            for letters in [false, true] {
                let forms = Forms {
                    letters,
                    ..Forms::default()
                };
                let line = line(&row, 7, &options, forms).unwrap_or_else(|e| panic!("{e}"));
                assert_eq!(line.latex, latex::canonical(&row));
                assert!(line
                    .points
                    .iter()
                    .all(|p| (p.letter as usize) < line.graph.symbols.len()));
            }
        }
    }

    /// M8.17b: every x of a line becomes two diagonals of 12 points over the
    /// box of the round x, in its time span; the other symbols keep their
    /// points; times still increase and strokes stay within one symbol.
    #[test]
    fn crossed_x_redraws_every_x_as_two_diagonals_and_nothing_else() {
        let options = FormulaOptions::default();
        let row = latex::parse(r"x ^ { 2 } + 2 x y = \frac { x } { 3 }").unwrap();
        let line = line(&row, 7, &options, Forms::default()).unwrap();
        let xs: Vec<u32> = (0..line.graph.symbols.len() as u32)
            .filter(|&k| line.graph.symbols[k as usize].symbol.latex() == "x")
            .collect();
        assert_eq!(xs.len(), 3);
        let mut points = line.points.clone();
        cross_every_x(&mut points, &line.graph, &mut Rng::with_seed(5));
        let of = |pts: &[PenPoint], k: u32| -> Vec<PenPoint> {
            pts.iter().filter(|p| p.letter == k).cloned().collect()
        };
        for k in 0..line.graph.symbols.len() as u32 {
            let (old, new) = (of(&line.points, k), of(&points, k));
            if !xs.contains(&k) {
                assert_eq!(old, new, "symbol {k} changed");
                continue;
            }
            assert_eq!(new.len(), 24);
            assert_eq!(new.iter().filter(|p| p.pen_down == 0).count(), 2);
            let bbox = |pts: &[PenPoint]| {
                pts.iter()
                    .fold((f64::MAX, f64::MIN, f64::MAX, f64::MIN), |b, p| {
                        (b.0.min(p.x), b.1.max(p.x), b.2.min(p.y), b.3.max(p.y))
                    })
            };
            let (a, b) = (bbox(&old), bbox(&new));
            let (w, h) = (a.1 - a.0, a.3 - a.2);
            // Corners move by at most 5 % of the box, bows add at most 8 % of
            // the diagonal: the cross stays near the box of the round x.
            let slack = 0.05 * w.max(h) + 0.08 * w.hypot(h);
            assert!((a.0 - b.0).abs() <= slack && (a.1 - b.1).abs() <= slack);
            assert!((a.2 - b.2).abs() <= slack && (a.3 - b.3).abs() <= slack);
            assert!(new[0].time_ms >= old[0].time_ms);
            assert!(new[23].time_ms <= old[old.len() - 1].time_ms.max(old[0].time_ms + 1.));
        }
        assert!(points.windows(2).all(|w| w[0].time_ms <= w[1].time_ms));
        let mut lines = vec![line];
        lines[0].points = points;
        strokes(&lines).expect("no stroke spans two symbols");
    }

    /// M8.17b: crossed_x 0 is the default and draws the pages of before; it
    /// must lie within [0, 1].
    #[test]
    fn crossed_x_defaults_to_zero_and_is_bounded() {
        let base = include_str!("../../../data/synth/math-m812-c1.toml");
        let cfg: MathConfig = toml::from_str(base).unwrap();
        assert_eq!(cfg.formula.crossed_x, 0.);
        for bad in ["-0.1", "1.5"] {
            let text = base.replace("[formula]", &format!("[formula]\ncrossed_x = {bad}"));
            let cfg: MathConfig = toml::from_str(&text).unwrap();
            assert!(cfg.validate().is_err(), "{bad}");
        }
        let xc: MathConfig =
            toml::from_str(include_str!("../../../data/synth/math-m817b-xc.toml")).unwrap();
        xc.validate().unwrap();
        assert_eq!(xc.formula.crossed_x, 1.);
    }

    /// M8.18: t_joined 0 is the default; it must lie within [0, 1]; the
    /// supplement config asks for it on every page.
    #[test]
    fn t_joined_defaults_to_zero_and_is_bounded() {
        let base = include_str!("../../../data/synth/math-m812-c1.toml");
        let cfg: MathConfig = toml::from_str(base).unwrap();
        assert_eq!(cfg.formula.t_joined, 0.);
        for bad in ["-0.1", "1.5"] {
            let text = base.replace("[formula]", &format!("[formula]\nt_joined = {bad}"));
            let cfg: MathConfig = toml::from_str(&text).unwrap();
            assert!(cfg.validate().is_err(), "{bad}");
        }
        let t1: MathConfig =
            toml::from_str(include_str!("../../../data/synth/math-m818-t1.toml")).unwrap();
        t1.validate().unwrap();
        assert_eq!(t1.formula.t_joined, 0.5);
        assert_eq!(t1.formula.parametric, 0.5);
        // M8.18c: the light supplement is t1 with half the pages.
        let t1h_text = include_str!("../../../data/synth/math-m818c-t1h.toml");
        let t1h: MathConfig = toml::from_str(t1h_text).unwrap();
        t1h.validate().unwrap();
        assert_eq!((t1.samples, t1h.samples), (2000, 1000));
        let body = |text: &str| -> String {
            text.lines()
                .filter(|l| !l.starts_with('#') && !l.starts_with("samples"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert_eq!(
            body(t1h_text),
            body(include_str!("../../../data/synth/math-m818-t1.toml"))
        );
        assert_eq!(cfg.formula.parametric, 0.);
        for bad in ["-0.1", "1.5"] {
            let text = base.replace("[formula]", &format!("[formula]\nparametric = {bad}"));
            let cfg: MathConfig = toml::from_str(&text).unwrap();
            assert!(cfg.validate().is_err(), "{bad}");
        }
        let probe: MathConfig =
            toml::from_str(include_str!("../../../data/synth/math-m818-probe.toml")).unwrap();
        probe.validate().unwrap();
        assert_eq!(
            (probe.formula.t_joined, probe.formula.parametric),
            (0.5, 1.)
        );
    }

    /// M8.18: with the engine's joined t, every t of a page is one stroke,
    /// in one form for the whole page, and the truth still reads `t`.
    #[test]
    fn joined_t_writes_every_t_of_a_page_in_one_stroke_and_one_form() {
        let rows = [
            r"x ( t ) = 2 t + 1",
            r"y ( t ) = t ^ { 2 } - 3",
            r"t = \frac { 1 } { 2 }",
        ];
        for (joined_t, strokes) in [(0., 2), (1., 1)] {
            let options = FormulaOptions {
                joined_t,
                ..FormulaOptions::default()
            };
            for seed in 0..8 {
                let mut rng = Rng::with_seed(seed);
                let mut habits = HashMap::new();
                let mut forms = Vec::new();
                for source in rows {
                    let row = latex::parse(source).unwrap();
                    let line = consistent(&row, &options, Forms::default(), &mut habits, &mut rng)
                        .unwrap();
                    assert_eq!(line.latex, latex::canonical(&row));
                    for k in 0..line.graph.symbols.len() as u32 {
                        if line.graph.symbols[k as usize].symbol.latex() != "t" {
                            continue;
                        }
                        let starts = line
                            .points
                            .iter()
                            .filter(|p| p.letter == k && p.pen_down == 0)
                            .count();
                        assert_eq!(starts, strokes, "seed {seed}, {source}");
                    }
                    forms.extend(
                        line.habits
                            .iter()
                            .zip(&line.variants)
                            .filter(|(key, _)| key.as_str() == "t")
                            .map(|(_, &v)| v),
                    );
                }
                assert!(!forms.is_empty());
                assert!(
                    forms.iter().all(|&v| v == forms[0]),
                    "seed {seed}: {forms:?}"
                );
            }
        }
    }

    /// The families of amendment 1 and the quantified sentences that now use
    /// the number sets: every line is drawn by the engine, maps back to its
    /// layout graph, and passes both structure checks.
    #[test]
    fn amendment_one_families_are_drawn_and_well_formed() {
        use inkcommons_recognizer::math_structure::{syntax_violations, violations};
        let options = FormulaOptions::default();
        let limits = Limits {
            max_depth: 4,
            max_symbols: 48,
        };
        let mut rng = Rng::with_seed(182);
        for family in ["number-sets", "complex-arg", "limits-ell", "quantified"] {
            let weights: Vec<f64> = formula::template_names(Grammar::Three)
                .map(|t| f64::from(u8::from(t == family)))
                .collect();
            for page in 0..40 {
                let drawn = formula::sample(&mut rng, limits, Some(&weights), Grammar::Three);
                assert_eq!(drawn.template, family);
                for row in &drawn.lines {
                    let text = latex::canonical(row);
                    let graph = LabelGraph::from_tree(row);
                    assert_eq!(syntax_violations(&graph), 0, "{text}");
                    assert_eq!(violations(&graph), 0, "{text}");
                    let forms = Forms {
                        letters: page % 2 == 1,
                        ..Forms::default()
                    };
                    line(row, rng.u64(..), &options, forms)
                        .unwrap_or_else(|e| panic!("{text}: {e}"));
                }
            }
        }
    }
}
