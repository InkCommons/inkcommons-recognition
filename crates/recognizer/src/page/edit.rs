//! Host corrections of the analysed partition, keyed by stable stroke IDs.
//!
//! Each analysis pass starts from the fresh layout and applies the active
//! overrides in the order the host gave them. The result is therefore a pure
//! function of the ink, its IDs and the override list: undoing an edit or
//! removing an override gives back the earlier partition. An override whose
//! strokes are absent, empty or not in a text line where it needs one is
//! dormant: it changes nothing but stays active for later revisions.
use super::{PageLayout, TextLine};
use crate::Ink;
use std::collections::BTreeMap;

/// Target class of [`Override::Class`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize, serde::Serialize),
    serde(rename_all = "lowercase")
)]
pub enum StrokeClass {
    /// A text line of its own, unless the stroke is already text.
    Text,
    /// A drawing of its own.
    Drawing,
}

/// One correction. Fields are host stroke IDs, as passed to `update`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize, serde::Serialize),
    serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)
)]
pub enum Override {
    /// Move `stroke` into the text line holding `anchor`, as a word of its
    /// own placed by its left edge. Nothing happens if it is already there.
    ToLine { stroke: u64, anchor: u64 },
    /// Move `stroke` into the word holding `anchor`, possibly on another line.
    ToWord { stroke: u64, anchor: u64 },
    /// Join the word holding `b` into the word holding `a`. A word from
    /// another line leaves that line.
    Merge { a: u64, b: u64 },
    /// Detach the present text strokes from their words into one new word,
    /// in the line of the first of them.
    Split { strokes: Vec<u64> },
    /// Reclassify one stroke.
    Class { stroke: u64, class: StrokeClass },
}

/// Apply `overrides` in order to a layout of `ink`, whose strokes carry the
/// unique host `ids`. Keeps a full partition of the page ordinals.
pub fn apply_overrides(layout: &mut PageLayout, ink: &Ink, ids: &[u64], overrides: &[Override]) {
    if overrides.is_empty() {
        return;
    }
    let ordinal: BTreeMap<u64, u32> = ids
        .iter()
        .enumerate()
        .filter(|(i, _)| ink.strokes.get(*i).is_some_and(|s| !s.points.is_empty()))
        .map(|(i, &id)| (id, i as u32))
        .collect();
    let mut page = Work::new(layout, ink);
    for o in overrides {
        let find = |id: &u64| ordinal.get(id).copied();
        match *o {
            Override::ToLine { stroke, anchor } => {
                if let (Some(s), Some(a)) = (find(&stroke), find(&anchor)) {
                    page.move_to_line(s, a);
                }
            }
            Override::ToWord { stroke, anchor } => {
                if let (Some(s), Some(a)) = (find(&stroke), find(&anchor)) {
                    page.move_to_word(s, a);
                }
            }
            Override::Merge { a, b } => {
                if let (Some(a), Some(b)) = (find(&a), find(&b)) {
                    page.merge(a, b);
                }
            }
            Override::Split { ref strokes } => {
                let strokes: Vec<_> = strokes.iter().filter_map(find).collect();
                page.split(&strokes);
            }
            Override::Class { stroke, class } => {
                if let Some(s) = find(&stroke) {
                    page.class(s, class);
                }
            }
        }
    }
    page.finish(layout);
}

struct Work<'a> {
    ink: &'a Ink,
    lines: Vec<Vec<Vec<u32>>>,
    drawings: Vec<Vec<u32>>,
    math: Vec<Vec<u32>>,
    unresolved: Vec<u32>,
}

impl<'a> Work<'a> {
    fn new(layout: &PageLayout, ink: &'a Ink) -> Self {
        Self {
            ink,
            lines: layout.lines.iter().map(|l| l.words.clone()).collect(),
            drawings: layout.drawings.clone(),
            math: layout.math.clone(),
            unresolved: layout.unresolved.clone(),
        }
    }

    fn text(&self, s: u32) -> Option<(usize, usize)> {
        self.lines.iter().enumerate().find_map(|(l, words)| {
            let w = words.iter().position(|word| word.contains(&s))?;
            Some((l, w))
        })
    }

    // Remove one ordinal from wherever it is, then drop empty groups.
    fn take(&mut self, s: u32) {
        for word in self.lines.iter_mut().flatten() {
            word.retain(|&i| i != s);
        }
        for group in self.drawings.iter_mut().chain(&mut self.math) {
            group.retain(|&i| i != s);
        }
        self.unresolved.retain(|&i| i != s);
        self.prune();
    }

    fn prune(&mut self) {
        for words in &mut self.lines {
            words.retain(|w| !w.is_empty());
        }
        self.lines.retain(|l| !l.is_empty());
        self.drawings.retain(|g| !g.is_empty());
        self.math.retain(|g| !g.is_empty());
    }

    fn left(&self, word: &[u32]) -> f32 {
        word.iter()
            .flat_map(|&i| &self.ink.strokes[i as usize].points)
            .map(|p| p.x)
            .fold(f32::INFINITY, f32::min)
    }

    // Median of the strokes' lower edges, as a line ordering key.
    fn bottom(&self, words: &[Vec<u32>]) -> f32 {
        let mut ys: Vec<f32> = words
            .iter()
            .flatten()
            .map(|&i| {
                self.ink.strokes[i as usize]
                    .points
                    .iter()
                    .map(|p| p.y)
                    .fold(f32::NEG_INFINITY, f32::max)
            })
            .collect();
        ys.sort_by(f32::total_cmp);
        ys[ys.len() / 2]
    }

    // Insert a word by left edge, keeping the existing order otherwise.
    fn insert_word(&mut self, l: usize, word: Vec<u32>) {
        let x = self.left(&word);
        let at = self.lines[l]
            .iter()
            .position(|w| self.left(w) > x)
            .unwrap_or(self.lines[l].len());
        self.lines[l].insert(at, word);
    }

    fn move_to_line(&mut self, s: u32, anchor: u32) {
        let Some((target, _)) = self.text(anchor) else {
            return;
        };
        if s == anchor || self.text(s).is_some_and(|(l, _)| l == target) {
            return;
        }
        let keep = self.lines[target][0][0];
        self.take(s);
        let (l, _) = self.text(keep).unwrap();
        self.insert_word(l, vec![s]);
    }

    fn move_to_word(&mut self, s: u32, anchor: u32) {
        if s == anchor || self.text(anchor).is_none() {
            return;
        }
        self.take(s);
        let (l, w) = self.text(anchor).unwrap();
        self.lines[l][w].push(s);
    }

    fn merge(&mut self, a: u32, b: u32) {
        let (Some((la, wa)), Some((lb, wb))) = (self.text(a), self.text(b)) else {
            return;
        };
        if (la, wa) == (lb, wb) {
            return;
        }
        let moved = self.lines[lb].remove(wb);
        let (l, w) = if la == lb && wb < wa {
            (la, wa - 1)
        } else {
            (la, wa)
        };
        self.lines[l][w].extend(moved);
        self.prune();
    }

    fn split(&mut self, strokes: &[u32]) {
        let mut chosen: Vec<u32> = Vec::new();
        for &s in strokes {
            if self.text(s).is_some() && !chosen.contains(&s) {
                chosen.push(s);
            }
        }
        let Some(&first) = chosen.first() else {
            return;
        };
        let (l, _) = self.text(first).unwrap();
        // Keep a stroke of the target line that is not moving, if any.
        let keep = self.lines[l]
            .iter()
            .flatten()
            .find(|i| !chosen.contains(i))
            .copied();
        for &s in &chosen {
            self.take(s);
        }
        match keep.and_then(|k| self.text(k)) {
            Some((l, _)) => self.insert_word(l, chosen),
            // The whole line moved into one word: put it back as one line.
            None => self.insert_line(vec![chosen]),
        }
    }

    fn insert_line(&mut self, words: Vec<Vec<u32>>) {
        let y = self.bottom(&words);
        let at = self
            .lines
            .iter()
            .position(|l| self.bottom(l) > y)
            .unwrap_or(self.lines.len());
        self.lines.insert(at, words);
    }

    fn class(&mut self, s: u32, class: StrokeClass) {
        match class {
            StrokeClass::Text => {
                if self.text(s).is_none() {
                    self.take(s);
                    self.insert_line(vec![vec![s]]);
                }
            }
            StrokeClass::Drawing => {
                if self.drawings.iter().any(|g| g == &[s]) {
                    return;
                }
                self.take(s);
                let at = self
                    .drawings
                    .iter()
                    .position(|g| g[0] > s)
                    .unwrap_or(self.drawings.len());
                self.drawings.insert(at, vec![s]);
            }
        }
    }

    fn finish(mut self, layout: &mut PageLayout) {
        self.prune();
        layout.lines = self
            .lines
            .into_iter()
            .map(|mut words| {
                for word in &mut words {
                    word.sort_unstable();
                }
                let mut strokes = words.concat();
                strokes.sort_unstable();
                TextLine { strokes, words }
            })
            .collect();
        layout.drawings = self.drawings;
        layout.math = self.math;
        self.unresolved.sort_unstable();
        layout.unresolved = self.unresolved;
    }
}
