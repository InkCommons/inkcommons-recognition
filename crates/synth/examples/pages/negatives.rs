//! Synthetic negatives for page analysis: punctuation, raised and lowered
//! symbols, and open drawings. Everything is rendered in memory by the MIT
//! Cursive engine or drawn as plain geometry. Truth comes from the engine's
//! letter indices and from the construction, never from the analyser.
use super::fixture::Truth;
use inkcommons_cursive::{layout_french_with_marks, FrenchHand, FrenchStyle, MarkSchedule, Writer};
use inkcommons_recognizer::{Ink, Point, Stroke};

/// Approximate x-height of both hands in engine units.
const X: f32 = 0.43;

/// What a labelled stroke is. Text strokes are the ordinary letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    Text,
    Punctuation,
    Script,
    Drawing,
}

pub const CLASSES: [Class; 4] = [
    Class::Text,
    Class::Punctuation,
    Class::Script,
    Class::Drawing,
];

impl Class {
    pub fn name(self) -> &'static str {
        match self {
            Class::Text => "text",
            Class::Punctuation => "punctuation",
            Class::Script => "script",
            Class::Drawing => "drawing",
        }
    }
}

/// A page and its truth. `Truth::lines` lists words in reading order with
/// page ordinals. A punctuation mark belongs to the word it follows, a
/// script forms a word of its own and drawings are listed in `drawings`.
pub struct Negative {
    pub name: String,
    pub ink: Ink,
    pub truth: Truth,
    /// Class of every page ordinal.
    pub classes: Vec<Class>,
    /// Script strokes written above the baseline (exponents).
    pub raised: Vec<u32>,
}

#[derive(Default)]
struct Builder {
    ink: Ink,
    truth: Truth,
    classes: Vec<Class>,
    raised: Vec<u32>,
    time: f32,
}

// One rendered stroke before it receives a page ordinal.
struct Piece {
    points: Vec<Point>,
    // Letter index of the first sample in the rendered text.
    letter: usize,
}

impl Builder {
    fn push(&mut self, mut points: Vec<Point>, class: Class) -> u32 {
        let start = points[0].t.unwrap_or(0.);
        for p in &mut points {
            p.t = Some(self.time + (p.t.unwrap_or(start) - start));
        }
        self.time = points.last().unwrap().t.unwrap() + 40.;
        let id = self.ink.strokes.len() as u32;
        self.ink.strokes.push(Stroke { points });
        self.classes.push(class);
        id
    }

    fn finish(self, name: impl Into<String>) -> Negative {
        Negative {
            name: name.into(),
            ink: self.ink,
            truth: self.truth,
            classes: self.classes,
            raised: self.raised,
        }
    }
}

// Render a text line with the engine at (dx, dy). The engine draws y
// downwards with the baseline at zero and an x-height of about one unit.
fn render(text: &str, seed: u64, hand: FrenchHand, dx: f32, dy: f32) -> Vec<Piece> {
    let gesture = layout_french_with_marks(
        text,
        seed,
        &hand.pen(),
        &FrenchStyle::default(),
        hand,
        &Writer::default(),
        MarkSchedule::default(),
    )
    .unwrap();
    let mut pieces = Vec::new();
    for samples in gesture.points.chunk_by(|_, q| q.pen_down != 0) {
        pieces.push(Piece {
            points: samples
                .iter()
                .map(|p| Point {
                    x: p.x as f32 + dx,
                    y: p.y as f32 + dy,
                    pressure: Some(p.pressure as f32),
                    t: Some(p.time_ms as f32),
                })
                .collect(),
            letter: samples[0].letter as usize,
        });
    }
    pieces
}

fn word_of(text: &str, letter: usize) -> usize {
    text.chars().take(letter).filter(|&c| c == ' ').count()
}

fn is_punctuation(c: char) -> bool {
    ".,;:'!?".contains(c)
}

// Place each prose line and push its word list to the truth. Strokes of
// punctuation characters are labelled; they belong to their word in truth.
fn prose(b: &mut Builder, lines: &[&str], seed: u64, hand: FrenchHand, pitch: f32) {
    for (row, text) in lines.iter().enumerate() {
        let letters: Vec<_> = text.chars().collect();
        let mut words = vec![Vec::new(); text.split_whitespace().count()];
        for piece in render(text, seed + row as u64, hand, 0., pitch * row as f32) {
            let c = letters[piece.letter.min(letters.len() - 1)];
            let class = if is_punctuation(c) {
                Class::Punctuation
            } else {
                Class::Text
            };
            let id = b.push(piece.points, class);
            words[word_of(text, piece.letter)].push(id);
        }
        b.truth.lines.push(words);
    }
}

// Bounds of a set of points: left, top, right, bottom.
fn bounds(points: &[Point]) -> (f32, f32, f32, f32) {
    points.iter().fold(
        (f32::MAX, f32::MAX, f32::MIN, f32::MIN),
        |(l, t, r, d), p| (l.min(p.x), t.min(p.y), r.max(p.x), d.max(p.y)),
    )
}

fn polyline(xy: &[(f32, f32)], steps: usize) -> Vec<Point> {
    let mut points = Vec::new();
    for pair in xy.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        for k in 0..steps {
            let s = k as f32 / steps as f32;
            points.push(Point::new(x0 + s * (x1 - x0), y0 + s * (y1 - y0)));
        }
    }
    let &(x, y) = xy.last().unwrap();
    points.push(Point::new(x, y));
    for (k, p) in points.iter_mut().enumerate() {
        p.t = Some(8. * k as f32);
        p.pressure = Some(0.6);
    }
    points
}

fn curve(n: usize, f: impl Fn(f32) -> (f32, f32)) -> Vec<(f32, f32)> {
    (0..=n).map(|k| f(k as f32 / n as f32)).collect()
}

/// Punctuation pages. Commas, full stops, apostrophes, colons and
/// semicolons sit near words with dots and accents, on tight and loose
/// line pitches, so a mark at a baseline can look like a dot of the line
/// below.
pub fn punctuation() -> Vec<Negative> {
    let mut out = Vec::new();
    let pages: [(&str, FrenchHand, [&str; 3], u64); 4] = [
        (
            "punct fr anglaise",
            FrenchHand::Anglaise,
            ["voici, le lac.", "l'ami dit : oui", "il lit; il rit."],
            110,
        ),
        (
            "punct en anglaise",
            FrenchHand::Anglaise,
            [
                "it is late, isn't it",
                "time to sit; quiet.",
                "we did it: fine",
            ],
            120,
        ),
        (
            "punct fr connected",
            FrenchHand::Connected,
            ["un ami, ici.", "j'ai dit : vite", "le midi; il lit."],
            130,
        ),
        (
            "punct en connected",
            FrenchHand::Connected,
            ["a kite, a bird.", "it's fine: visit", "sit, wait. quiet"],
            140,
        ),
    ];
    for (name, hand, lines, seed) in pages {
        for apart in [3., 5.] {
            let pitch = apart * X;
            let mut b = Builder::default();
            prose(&mut b, &lines, seed, hand, pitch);
            out.push(b.finish(format!("{name}, lines {apart} x-heights apart")));
        }
    }
    out
}

/// Raised and lowered symbols: exponents and indices written after a word
/// or a letter, from engine digits and letters at 0.6 scale.
pub fn scripts() -> Vec<Negative> {
    let mut out = Vec::new();
    // Base text, then for each script: word index it follows, glyph, raised.
    type Spec = (&'static str, &'static [(usize, &'static str, bool)]);
    let pages: [(&str, FrenchHand, [Spec; 3], u64); 2] = [
        (
            "scripts anglaise",
            FrenchHand::Anglaise,
            [
                ("une aire de 4 m vue", &[(4, "2", true)]),
                ("le cas a puis b ici", &[(2, "1", false), (4, "2", false)]),
                ("soit x et la suite u", &[(1, "3", true), (4, "n", false)]),
            ],
            210,
        ),
        (
            "scripts connected",
            FrenchHand::Connected,
            [
                ("the area is 9 m here", &[(4, "2", true)]),
                ("take v and then w now", &[(1, "0", false), (4, "2", true)]),
                ("the term x in a sum", &[(2, "k", false), (2, "2", true)]),
            ],
            220,
        ),
    ];
    for (name, hand, lines, seed) in pages {
        for apart in [3.5, 5.] {
            let pitch = apart * X;
            let mut b = Builder::default();
            for (row, (text, specs)) in lines.iter().enumerate() {
                let dy = pitch * row as f32;
                let mut words = vec![Vec::new(); text.split_whitespace().count()];
                let pieces = render(text, seed + row as u64, hand, 0., dy);
                // Right edge of each word, from its own strokes.
                let mut right = vec![f32::MIN; words.len()];
                for piece in &pieces {
                    let w = word_of(text, piece.letter);
                    right[w] = right[w].max(bounds(&piece.points).2);
                }
                // Shift later words right to leave room for the scripts.
                let shift = |w: usize| 1.3 * X * specs.iter().filter(|s| s.0 < w).count() as f32;
                for piece in pieces {
                    let w = word_of(text, piece.letter);
                    let mut points = piece.points;
                    for p in &mut points {
                        p.x += shift(w);
                    }
                    words[w].push(b.push(points, Class::Text));
                }
                let mut extra = Vec::new();
                for (k, &(after, glyph, raised)) in specs.iter().enumerate() {
                    let x = right[after] + shift(after) + 0.15 * X;
                    let mut ids = Vec::new();
                    for piece in render(glyph, seed + 50 + k as u64, hand, 0., 0.) {
                        let (l, _, _, _) = bounds(&piece.points);
                        let points = piece
                            .points
                            .into_iter()
                            .map(|mut p| {
                                p.x = x + 0.6 * (p.x - l);
                                // Baseline at 0: raise the bottom by half the x-height
                                // or lower it to 0.7 x-height below.
                                p.y = dy + 0.6 * p.y + if raised { -0.5 * X } else { 0.7 * X };
                                p
                            })
                            .collect();
                        let id = b.push(points, Class::Script);
                        if raised {
                            b.raised.push(id);
                        }
                        ids.push(id);
                    }
                    extra.push((after, ids));
                }
                // A script is a word of its own, right after its base.
                let mut ordered = Vec::new();
                for (w, ids) in words.into_iter().enumerate() {
                    ordered.push(ids);
                    for (after, s) in &extra {
                        if *after == w {
                            ordered.push(s.clone());
                        }
                    }
                }
                b.truth.lines.push(ordered);
            }
            out.push(b.finish(format!("{name}, lines {apart} x-heights apart")));
        }
    }
    out
}

/// Open drawings: underlines (straight and wavy), an arc over a word, a
/// one-stroke arrow and a two-stroke arrow between lines, and an open
/// curve in the margin.
pub fn drawings() -> Vec<Negative> {
    let mut out = Vec::new();
    let pages: [(&str, FrenchHand, [&str; 3], u64); 2] = [
        (
            "drawings anglaise",
            FrenchHand::Anglaise,
            ["voir la note", "le lac est bleu", "puis la rive"],
            310,
        ),
        (
            "drawings connected",
            FrenchHand::Connected,
            ["see the note", "the lake is blue", "then the shore"],
            320,
        ),
    ];
    for (name, hand, lines, seed) in pages {
        let pitch = 6. * X;
        let mut b = Builder::default();
        prose(&mut b, &lines, seed, hand, pitch);
        let line_box = |b: &Builder, row: usize, word: Option<usize>| {
            let ids: Vec<u32> = match word {
                Some(w) => b.truth.lines[row][w].clone(),
                None => b.truth.lines[row].concat(),
            };
            ids.iter()
                .map(|&i| bounds(&b.ink.strokes[i as usize].points))
                .fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |a, c| {
                    (a.0.min(c.0), a.1.min(c.1), a.2.max(c.2), a.3.max(c.3))
                })
        };
        let add = |b: &mut Builder, group: Vec<Vec<(f32, f32)>>| {
            let ids = group
                .into_iter()
                .map(|xy| b.push(polyline(&xy, 6), Class::Drawing))
                .collect();
            b.truth.drawings.push(ids);
        };
        // Straight underline below the last word of line 1.
        let (l, _, r, _) = line_box(&b, 0, Some(2));
        add(
            &mut b,
            vec![vec![(l - 0.2 * X, 0.3 * X), (r + 0.2 * X, 0.35 * X)]],
        );
        // Wavy underline below the second word of line 2.
        let (l, _, r, _) = line_box(&b, 1, Some(1));
        let y = pitch + 0.4 * X;
        add(
            &mut b,
            vec![curve(24, |s| {
                (
                    l + s * (r - l),
                    y + 0.12 * X * (s * 6. * std::f32::consts::PI).sin(),
                )
            })],
        );
        // Open arc over the first word of line 3.
        let (l, t, r, _) = line_box(&b, 2, Some(0));
        add(
            &mut b,
            vec![curve(24, |s| {
                let a = std::f32::consts::PI * s;
                (
                    (l + r) * 0.5 - 0.5 * (r - l) * a.cos(),
                    t - 0.4 * X - 1.5 * X * a.sin(),
                )
            })],
        );
        // One-stroke arrow from the end of line 1 down to line 2, head drawn
        // without lifting the pen.
        let (_, _, r, _) = line_box(&b, 0, None);
        let (x0, y0, x1, y1) = (r + 1.2 * X, -0.8 * X, r + 3. * X, pitch - 1.2 * X);
        add(
            &mut b,
            vec![vec![
                (x0, y0),
                (x1, y1),
                (x1 - 0.7 * X, y1 - 0.2 * X),
                (x1, y1),
                (x1 + 0.05 * X, y1 - 0.75 * X),
            ]],
        );
        // Two-stroke arrow in the left margin: shaft, then a separate head.
        let (x, y) = (-6. * X, 2. * pitch - 0.5 * X);
        add(
            &mut b,
            vec![
                vec![(x, y), (x + 4.5 * X, y)],
                vec![
                    (x + 3.9 * X, y - 0.6 * X),
                    (x + 4.5 * X, y),
                    (x + 3.9 * X, y + 0.6 * X),
                ],
            ],
        );
        // Open curve in the right margin, like a brace without its point.
        let (_, _, r, _) = line_box(&b, 1, None);
        add(
            &mut b,
            vec![curve(30, |s| {
                let a = std::f32::consts::PI * (s - 0.5);
                (
                    r + 4. * X + 1.2 * X * a.cos(),
                    pitch * (0.5 + 1.6 * (s - 0.5)) - 0.5 * X,
                )
            })],
        );
        out.push(b.finish(name));
    }
    out
}

pub fn all() -> Vec<Negative> {
    let mut out = punctuation();
    out.extend(scripts());
    out.extend(drawings());
    out
}

/// Outcome counts of one class: correct, wrong and unresolved strokes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub correct: usize,
    pub wrong: usize,
    pub abstained: usize,
}

impl Counts {
    pub fn total(self) -> usize {
        self.correct + self.wrong + self.abstained
    }
    /// Correct among the strokes the analyser placed.
    pub fn precision(self) -> Option<f64> {
        let placed = self.correct + self.wrong;
        (placed > 0).then_some(self.correct as f64 / placed as f64)
    }
    pub fn recall(self) -> Option<f64> {
        (self.total() > 0).then_some(self.correct as f64 / self.total() as f64)
    }
    pub fn abstention(self) -> Option<f64> {
        (self.total() > 0).then_some(self.abstained as f64 / self.total() as f64)
    }
    pub fn add(&mut self, other: Counts) {
        self.correct += other.correct;
        self.wrong += other.wrong;
        self.abstained += other.abstained;
    }
}

/// Score every non-empty stroke by class.
///
/// - Text is correct when its line and its word hold exactly the truth
///   letters (other classes ignored).
/// - Punctuation is correct in the truth line, either in a word without
///   letters or in a word holding all letters of the word it follows (a
///   word merge is scored with text, not here).
/// - A script is correct in the truth line, in a word without letters.
/// - A drawing is correct in a drawing region without other classes.
///
/// Unresolved strokes are abstentions. Everything else is wrong.
pub fn score(neg: &Negative, page: &inkcommons_recognizer::page::PageLayout) -> [Counts; 4] {
    use std::collections::BTreeSet;
    let letters = |ids: &[u32]| -> BTreeSet<u32> {
        ids.iter()
            .copied()
            .filter(|&i| neg.classes[i as usize] == Class::Text)
            .collect()
    };
    let truth_line = |i: u32| {
        neg.truth
            .lines
            .iter()
            .find(|l| l.iter().flatten().any(|&j| j == i))
    };
    let mut out = [Counts::default(); 4];
    for (i, &class) in neg.classes.iter().enumerate() {
        let i = i as u32;
        if neg.ink.strokes[i as usize].points.is_empty() {
            continue;
        }
        let slot = &mut out[CLASSES.iter().position(|&c| c == class).unwrap()];
        if page.unresolved.contains(&i) {
            slot.abstained += 1;
            continue;
        }
        let ok = match class {
            Class::Drawing => page
                .drawings
                .iter()
                .find(|d| d.contains(&i))
                .is_some_and(|d| d.iter().all(|&j| neg.classes[j as usize] == Class::Drawing)),
            _ => {
                let line = page.lines.iter().find(|l| l.strokes.contains(&i));
                let word = line.and_then(|l| l.words.iter().find(|w| w.contains(&i)));
                let truth = truth_line(i);
                let truth_word = truth.and_then(|l| {
                    let w = l.iter().position(|w| w.contains(&i))?;
                    // Spaced punctuation follows the previous word.
                    match w {
                        0 => l.first(),
                        _ if letters(&l[w]).is_empty() => l.get(w - 1),
                        _ => l.get(w),
                    }
                });
                match (line, word, truth, truth_word) {
                    (Some(line), Some(word), Some(truth), Some(truth_word)) => {
                        let mine_line = letters(&line.strokes);
                        let same_line = if class == Class::Text {
                            mine_line == letters(&truth.concat())
                        } else {
                            // The truth line sharing most letters with the
                            // predicted line, so a text error elsewhere on
                            // the line does not count against the mark.
                            let shared = |l: &Vec<Vec<u32>>| {
                                letters(&l.concat()).intersection(&mine_line).count()
                            };
                            let best = neg.truth.lines.iter().max_by_key(|l| shared(l));
                            best.is_some_and(|l| std::ptr::eq(l, truth) && shared(l) > 0)
                        };
                        let mine = letters(word);
                        same_line
                            && match class {
                                Class::Text => mine == letters(truth_word),
                                // With the word it follows, even if that word
                                // was merged with a neighbour, or alone.
                                Class::Punctuation => {
                                    mine.is_empty() || mine.is_superset(&letters(truth_word))
                                }
                                _ => mine.is_empty(),
                            }
                    }
                    _ => false,
                }
            }
        };
        if ok {
            slot.correct += 1;
        } else {
            slot.wrong += 1;
        }
    }
    out
}
