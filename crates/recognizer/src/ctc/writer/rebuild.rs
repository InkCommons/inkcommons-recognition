//! Bounded, disposable rebuild from a frozen base. See ADR 0019.
use super::{draw, CtcRecognizer, Ink, Sample, WriterAdapter};
use crate::{metrics, preprocess::normalize_height, Options};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize),
    serde(rename_all = "camelCase", deny_unknown_fields)
)]
pub struct RebuildOptions {
    pub seed: u32,
    pub epochs: usize,
    pub learning_rate: f32,
    /// Number of samples, default ceil(N/5). Zero explicitly disables evaluation.
    pub holdout: Option<usize>,
}

impl Default for RebuildOptions {
    fn default() -> Self {
        Self {
            seed: 1729,
            epochs: 1,
            learning_rate: 0.003,
            holdout: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct WriterScore {
    pub exact_matches: usize,
    pub exact_match_rate: f64,
    pub edits: usize,
    pub characters: usize,
    pub cer: f64,
}

impl WriterScore {
    fn add(&mut self, reference: &str, prediction: &str, count: usize) {
        self.exact_matches += usize::from(reference == prediction);
        self.exact_match_rate = self.exact_matches as f64 / count as f64;
        let chars = |s: &str| metrics::normalize(s).chars().collect::<Vec<_>>();
        let target = chars(reference);
        self.characters += target.len();
        self.edits += metrics::edit_distance(&target, &chars(prediction));
        self.cer = if self.characters == 0 {
            f64::from(self.edits != 0)
        } else {
            self.edits as f64 / self.characters as f64
        };
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct RebuildReport {
    pub training: usize,
    pub updates: usize,
    /// Zero-based input ordinals, disjoint from every epoch.
    pub holdout: Vec<usize>,
    pub base: Option<WriterScore>,
    pub rebuilt: Option<WriterScore>,
}

#[derive(Debug, Clone, Copy)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct RebuildProgress {
    pub completed: usize,
    pub total: usize,
    pub index: usize,
    pub evaluating: bool,
}

// Ignore XML spelling, IDs, timing and pressure. The model sees geometry only.
fn geometry(ink: &Ink) -> [u8; 32] {
    let mut hash = Sha256::new();
    for stroke in normalize_height(ink).strokes {
        hash.update((stroke.points.len() as u32).to_le_bytes());
        for p in stroke.points {
            for v in [p.x, p.y] {
                hash.update((v + 0.).to_le_bytes()); // canonical positive zero
            }
        }
    }
    hash.finalize().into()
}

/// Add the ordered list with add_confirmed, then step until completed == total.
/// Drop to cancel. No live reader or saved adapter is ever modified.
pub struct WriterRebuild<'a> {
    writer: WriterAdapter<'a>,
    rate: f32,
    count: usize,
    seen: BTreeMap<[u8; 32], [u8; 32]>,
    train: Vec<Sample>,
    queries: Vec<(Ink, String)>,
    order: Vec<usize>,
    completed: usize,
    report: RebuildReport,
}

impl<'a> WriterRebuild<'a> {
    pub fn new(
        base: &'a CtcRecognizer,
        count: usize,
        options: RebuildOptions,
    ) -> Result<Self, &'static str> {
        if !(1..=256).contains(&count)
            || !(1..=5).contains(&options.epochs)
            || !(options.learning_rate > 0. && options.learning_rate <= 0.01)
        {
            return Err("invalid rebuild size, epochs or learning rate");
        }
        let held = options.holdout.unwrap_or(count.div_ceil(5));
        if held >= count || held > 64 {
            return Err("holdout must leave training samples and contain at most 64");
        }
        let writer = WriterAdapter::new(base, options.seed)?;
        let mut training: Vec<_> = (0..count).collect();
        let mut holdout = Vec::new();
        for i in 0..held {
            let at = draw(options.seed, u32::MAX as usize - i, training.len());
            holdout.push(training.remove(at));
        }
        holdout.sort_unstable();
        let mut order = Vec::new();
        for _ in 0..options.epochs {
            let mut pending = training.clone();
            while !pending.is_empty() {
                let at = draw(options.seed, order.len(), pending.len());
                order.push(pending.remove(at));
            }
        }
        let report = RebuildReport {
            training: training.len(),
            updates: order.len(),
            holdout,
            base: (held > 0).then(WriterScore::default),
            rebuilt: (held > 0).then(WriterScore::default),
        };
        Ok(Self {
            writer,
            rate: options.learning_rate,
            count,
            seen: BTreeMap::new(),
            train: Vec::new(),
            queries: Vec::new(),
            order,
            completed: 0,
            report,
        })
    }

    pub fn add_confirmed(&mut self, ink: &Ink, text: &str) -> Result<(), &'static str> {
        let index = self.seen.len();
        if index == self.count {
            return Err("rebuild list already full");
        }
        let sample = self.writer.prepare(ink, text)?;
        let key = geometry(ink);
        let id = Sha256::new()
            .chain_update(key)
            .chain_update(text.as_bytes())
            .finalize()
            .into();
        if let Some(previous) = self.seen.get(&key) {
            return Err(if previous == &id {
                "duplicate sample"
            } else {
                "conflicting reference for same ink"
            });
        }
        self.seen.insert(key, id);
        if self.report.holdout.contains(&index) {
            self.queries.push((ink.clone(), text.to_owned()));
        } else {
            self.train.push(sample);
        }
        Ok(())
    }

    fn total(&self) -> usize {
        self.order.len() + self.report.holdout.len()
    }

    /// One Adam update or one paired greedy reading. No partial exports.
    pub fn step(&mut self) -> Result<RebuildProgress, &'static str> {
        if self.seen.len() != self.count || self.completed == self.total() {
            return Err("rebuild list incomplete or run finished");
        }
        let evaluating = self.completed >= self.order.len();
        let index = if evaluating {
            let i = self.completed - self.order.len();
            let (ink, text) = &self.queries[i];
            let read = |r: &CtcRecognizer| {
                let opts = Options {
                    languages: r.languages.clone(),
                    max_candidates: 1,
                    ..Default::default()
                };
                r.recognize_greedy(ink, &opts)
                    .map_err(|_| "holdout decoding failed")
            };
            let base = read(self.writer.base)?;
            let rebuilt = read(self.writer.reader())?;
            for (score, result) in [
                (&mut self.report.base, base),
                (&mut self.report.rebuilt, rebuilt),
            ] {
                score
                    .as_mut()
                    .unwrap()
                    .add(text, result.best().map_or("", |c| &c.text), i + 1);
            }
            self.report.holdout[i]
        } else {
            let index = self.order[self.completed];
            let slot = index - self.report.holdout.partition_point(|&i| i < index);
            let mut next = self.writer.current.clone();
            next.train(&self.train[slot], self.rate)?;
            self.writer.validate_head(&mut next.reader)?;
            self.writer.current = next;
            index
        };
        self.completed += 1;
        Ok(RebuildProgress {
            completed: self.completed,
            total: self.total(),
            index,
            evaluating,
        })
    }

    pub fn report(&self) -> Result<&RebuildReport, &'static str> {
        if self.completed != self.total() {
            return Err("rebuild unfinished");
        }
        Ok(&self.report)
    }

    /// Explicitly request the evaluated head in ADR 0018 format.
    pub fn export_bytes(&self) -> Result<Vec<u8>, &'static str> {
        self.report()?;
        Ok(self.writer.export_bytes())
    }
}
