//! Local adaptation of the output projection with a frozen encoder.
use super::CtcRecognizer;
use crate::marks::delayed_marks;
use crate::{preprocess::preprocess_bounded, Ink, Options};
use sha2::{Digest, Sha256};

fn add(a: f64, b: f64) -> f64 {
    if a == f64::NEG_INFINITY {
        return b;
    }
    a.max(b) + (-(a - b).abs()).exp().ln_1p()
}

// Replace each logit with d(-log P(target) / target length) / d(logit).
// Alpha includes the current emission. Beta excludes it.
fn ctc(
    scores: &mut [f32],
    classes: usize,
    blank: usize,
    target: &[usize],
) -> Result<f64, &'static str> {
    let mut states = vec![blank];
    for &c in target {
        states.extend([c, blank]);
    }
    let n = states.len();
    let skip = |s: usize| s >= 2 && states[s] != blank && states[s] != states[s - 2];
    let mut alpha = vec![f64::NEG_INFINITY; n * (1 + scores.len() / classes)];
    alpha[0] = 0.;
    for (t, row) in scores.chunks_exact_mut(classes).enumerate() {
        let max = row.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let norm = row.iter().map(|x| (x - max).exp()).sum::<f32>().ln();
        for x in &mut *row {
            *x = (*x - max) - norm;
        }
        let (past, next) = alpha.split_at_mut((t + 1) * n);
        let prev = &past[t * n..];
        for s in 0..n {
            let mut p = prev[s];
            if s > 0 {
                p = add(p, prev[s - 1]);
            }
            if skip(s) {
                p = add(p, prev[s - 2]);
            }
            next[s] = p + f64::from(row[states[s]]);
        }
    }
    let end = alpha.len();
    let log_p = add(alpha[end - 1], alpha[end - 2]);
    if !log_p.is_finite() {
        return Err("impossible CTC target");
    }
    let mut beta = vec![f64::NEG_INFINITY; n];
    beta[n - 2..].fill(0.);
    let mut prev = beta.clone();
    for (row, a) in scores
        .chunks_exact_mut(classes)
        .zip(alpha[n..].chunks_exact(n))
        .rev()
    {
        prev.fill(f64::NEG_INFINITY);
        for s in 0..n {
            let p = beta[s] + f64::from(row[states[s]]);
            prev[s] = add(prev[s], p);
            if s > 0 {
                prev[s - 1] = add(prev[s - 1], p);
            }
            if skip(s) {
                prev[s - 2] = add(prev[s - 2], p);
            }
        }
        for x in &mut *row {
            *x = x.exp();
        }
        for s in 0..n {
            row[states[s]] -= (a[s] + beta[s] - log_p).exp() as f32;
        }
        for x in row {
            *x /= target.len() as f32;
        }
        std::mem::swap(&mut beta, &mut prev);
    }
    Ok(-log_p / target.len() as f64)
}

#[test]
fn loss_and_gradient() {
    // At uniform probabilities exactly one path gives aa in three frames.
    let mut scores = [0.; 9];
    let loss = ctc(&mut scores, 3, 2, &[0, 0]).unwrap();
    assert!((loss - 1.5 * 3f64.ln()).abs() < 1e-6);
    assert!(ctc(&mut scores[..6], 3, 2, &[0, 0]).is_err());
    let logits = [0.2, 0.3, -1., -0.5, 0.3, 1., 0.1, 0., 0.9, 0.4, -0.5, 0.8];
    for y in [[0, 0], [0, 1]] {
        let mut grad = logits;
        ctc(&mut grad, 3, 2, &y).unwrap();
        for (i, g) in grad.iter().enumerate() {
            let f = |delta| {
                let mut v = logits;
                v[i] += delta;
                ctc(&mut v, 3, 2, &y).unwrap()
            };
            assert!(((f(0.01) - f(-0.01)) / 0.02 - f64::from(*g)).abs() < 1e-4);
        }
    }
}

fn head_gradient(hidden: &[f32], scores: &[f32], width: usize, classes: usize) -> Vec<f32> {
    let mut grad = vec![0.; (width + 1) * classes];
    for (x, dy) in hidden.chunks_exact(width).zip(scores.chunks_exact(classes)) {
        // Packed by input channel. A final constant input accumulates db.
        for (row, v) in grad
            .chunks_exact_mut(classes)
            .zip(x.iter().copied().chain([1.]))
        {
            for (g, d) in row.iter_mut().zip(dy) {
                *g += v * d;
            }
        }
    }
    grad
}

mod rebuild;
pub use rebuild::{RebuildOptions, RebuildProgress, RebuildReport, WriterRebuild, WriterScore};

fn draw(seed: u32, step: usize, count: usize) -> usize {
    let mut hash = Sha256::new();
    hash.update(seed.to_le_bytes());
    hash.update((step as u32).to_le_bytes());
    u32::from_le_bytes(*hash.finalize().first_chunk().unwrap()) as usize % count
}

const MAX_STEPS: usize = 100;
const MAX_PENDING: usize = 28;
const MAGIC: &[u8; 4] = b"ICWA";
const VERSION: u32 = 1;
const HEADER: usize = 84;
/// Largest class count, including blank (ADR 0028). 116 + 4 × 129 × 256 =
/// 132,212 bytes at most per snapshot.
const MAX_WRITER_CLASSES: usize = 256;

struct Sample {
    rows: Vec<[f32; 3]>,
    target: Vec<usize>,
}

/// One committed Adam step. Loss is measured before the update.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct WriterStep {
    pub step: usize,
    /// Zero-based index in the pending list before removal.
    pub index: usize,
    pub frames: usize,
    pub loss: f64,
}

#[derive(Clone)]
struct State {
    reader: CtcRecognizer,
    moments: Vec<[f32; 2]>,
    step: usize,
}

impl State {
    fn new(base: &CtcRecognizer) -> Self {
        Self {
            reader: base.clone(), // The recurrent layers are shared and immutable.
            moments: vec![[0.; 2]; base.encoder.weight.len() + base.encoder.bias.len()],
            step: 0,
        }
    }

    fn train(&mut self, sample: &Sample, rate: f32) -> Result<f64, &'static str> {
        let enc = &mut self.reader.encoder;
        let (mut scores, hidden) = enc.forward(&sample.rows)?;
        let classes = enc.bias.len();
        let loss = ctc(
            &mut scores,
            classes,
            self.reader.alphabet.blank(),
            &sample.target,
        )?;
        let grad = head_gradient(&hidden, &scores, 2 * enc.hidden, classes);
        self.step += 1;
        let b1 = 1. - 0.9f32.powi(self.step as i32);
        let b2 = 1. - 0.999f32.powi(self.step as i32);
        let params = enc.weight.iter_mut().chain(&mut enc.bias);
        for ((p, [m, v]), g) in params.zip(&mut self.moments).zip(grad) {
            *m = 0.9 * *m + 0.1 * g;
            *v = 0.999 * *v + 0.001 * g * g;
            *p -= rate * (*m / b1) / ((*v / b2).sqrt() + 1e-8);
            if !m.is_finite() || !v.is_finite() {
                return Err("non-finite writer update");
            }
        }
        Ok(loss)
    }
}

/// Opt-in, in-memory head adaptation for a single writer. Only confirmed
/// samples belong here. Keep original ink separately. See crates/wasm/README.md.
pub struct WriterAdapter<'a> {
    base: &'a CtcRecognizer,
    base_hash: [u8; 32],
    seed: u32,
    current: State,
    previous: Option<State>,
    pending: Vec<Sample>,
}

impl<'a> WriterAdapter<'a> {
    /// Limit work and storage to preview dimensions or smaller.
    pub fn new(base: &'a CtcRecognizer, seed: u32) -> Result<Self, &'static str> {
        let enc = &base.encoder;
        if enc.hidden > 64 || enc.bias.len() > MAX_WRITER_CLASSES || enc.layers.len() > 3 {
            return Err("model exceeds writer limits");
        }
        Ok(Self {
            base,
            base_hash: base.base_hash.ok_or("expected an unmodified base model")?,
            seed,
            current: State::new(base),
            previous: None,
            pending: Vec::new(),
        })
    }

    /// The personalised model supports all the usual recognition methods.
    pub fn reader(&self) -> &CtcRecognizer {
        &self.current.reader
    }

    /// SHA-256 of the exact base safetensors file, for local storage keys.
    pub fn base_hash(&self) -> &[u8; 32] {
        &self.base_hash
    }

    /// Validate and queue features and exact Unicode labels without training.
    pub fn add_confirmed(&mut self, ink: &Ink, text: &str) -> Result<(), &'static str> {
        if self.pending.len() >= MAX_PENDING || self.current.step + self.pending.len() >= MAX_STEPS
        {
            return Err("writer sample or step limit reached");
        }
        self.pending.push(self.prepare(ink, text)?);
        Ok(())
    }

    fn prepare(&self, ink: &Ink, text: &str) -> Result<Sample, &'static str> {
        if text.is_empty() || text.len() > 256 || text.chars().count() > 64 {
            return Err("expected 1 to 64 target scalars");
        }
        if ink.strokes.len() > 256 || !(1..=8192).contains(&ink.point_count()) {
            return Err("invalid writer ink size");
        }
        let alphabet = &self.base.alphabet;
        let target = text
            .chars()
            .map(|c| {
                alphabet
                    .classes()
                    .iter()
                    .position(|v| *v == Some(c))
                    .ok_or("unknown character")
            })
            .collect::<Result<Vec<_>, _>>()?;
        // Train on the order that recognition reads by default.
        let order = delayed_marks(ink, Options::default().mark_order);
        let reordered = (!order.is_identity()).then(|| order.apply(ink));
        let rows = preprocess_bounded(reordered.as_ref().unwrap_or(ink), self.base.config, 512)
            .map_err(|_| "invalid ink or too many frames")?
            .rows;
        let repeats = target.windows(2).filter(|pair| pair[0] == pair[1]).count();
        if target.len() + repeats > rows.len() {
            return Err("impossible CTC target");
        }
        Ok(Sample { rows, target })
    }

    /// Consume one sample without replacement. Queue one at a time for
    /// presentation order, or several for a reproducible seeded draw.
    pub fn update(&mut self) -> Result<WriterStep, &'static str> {
        if self.pending.is_empty() {
            return Err("no confirmed samples");
        }
        // Counter-based selection makes rollback and reset deterministic.
        let index = draw(self.seed, self.current.step, self.pending.len());
        let sample = &self.pending[index];
        let mut next = self.current.clone();
        let loss = next.train(sample, 0.003)?;
        let result = WriterStep {
            step: next.step,
            index,
            frames: sample.rows.len(),
            loss,
        };
        self.validate_head(&mut next.reader)?;
        self.previous = Some(std::mem::replace(&mut self.current, next));
        self.pending.remove(index);
        Ok(result)
    }

    /// Restore the previous reader, Adam moments and step once. Consumed
    /// samples are discarded, never silently submitted for training again.
    pub fn undo(&mut self) -> bool {
        if let Some(previous) = self.previous.take() {
            self.current = previous;
            true
        } else {
            false
        }
    }

    /// Forget the head, optimiser, pending samples and undo history.
    pub fn reset(&mut self) {
        self.current = State::new(self.base);
        self.previous = None;
        self.pending.clear();
    }

    // ADR 0018. Derive every size from the validated base, never from input.
    fn file_size(&self) -> usize {
        let enc = &self.base.encoder;
        HEADER + 4 * (enc.weight.len() + enc.bias.len()) + 32
    }

    fn header(&self) -> [u8; HEADER] {
        let enc = &self.base.encoder;
        let mut bytes = [0; HEADER];
        bytes[..4].copy_from_slice(MAGIC);
        bytes[4..8].copy_from_slice(&VERSION.to_le_bytes());
        bytes[8..40].copy_from_slice(&self.base_hash);
        bytes[40..72].copy_from_slice(&self.base.alphabet_hash);
        bytes[72..76].copy_from_slice(&self.base.config.version.to_le_bytes());
        bytes[76..80].copy_from_slice(&(2 * enc.hidden as u32).to_le_bytes());
        bytes[80..].copy_from_slice(&(enc.bias.len() as u32).to_le_bytes());
        bytes
    }

    fn payload(&self, reader: &CtcRecognizer) -> Vec<u8> {
        let enc = &reader.encoder;
        let mut bytes = Vec::with_capacity(self.file_size());
        bytes.extend(self.header());
        for v in enc.weight.iter().chain(&enc.bias) {
            bytes.extend(v.to_le_bytes());
        }
        bytes
    }

    fn validate_head(&self, reader: &mut CtcRecognizer) -> Result<(), &'static str> {
        let base = &self.base.encoder;
        let enc = &reader.encoder;
        let mut changed = false;
        for (&value, &original) in enc
            .weight
            .iter()
            .chain(&enc.bias)
            .zip(base.weight.iter().chain(&base.bias))
        {
            if !value.is_finite() || (value - original).abs() > 4.0 {
                return Err("invalid writer parameter");
            }
            changed |= value.to_bits() != original.to_bits();
        }
        reader.base_hash = (!changed).then_some(self.base_hash);
        reader.model.version = if changed {
            let digest = Sha256::digest(self.payload(reader));
            format!("{}+writer.{}", self.base.model.version, hex::encode(digest))
        } else {
            self.base.model.version.clone()
        };
        Ok(())
    }

    /// Export a private v1 snapshot (ADR 0018) without samples or Adam state.
    pub fn export_bytes(&self) -> Vec<u8> {
        let mut bytes = self.payload(self.reader());
        let checksum = Sha256::digest(&bytes);
        bytes.extend(checksum);
        bytes
    }

    /// Validate before replacing the reader. A successful import starts fresh
    /// optimiser and sample state. A checksum does not authenticate the file.
    pub fn import_bytes(&mut self, bytes: &[u8]) -> Result<(), &'static str> {
        if bytes.len() != self.file_size() {
            return Err("invalid writer adapter length");
        }
        let header = self.header();
        if bytes[..8] != header[..8] {
            return Err("unsupported writer adapter format or version");
        }
        if bytes[8..HEADER] != header[8..] {
            return Err("incompatible writer adapter");
        }
        let (payload, checksum) = bytes.split_at(bytes.len() - 32);
        if Sha256::digest(payload)[..] != *checksum {
            return Err("invalid writer checksum");
        }
        let mut next = State::new(self.base);
        let enc = &mut next.reader.encoder;
        for (p, word) in enc
            .weight
            .iter_mut()
            .chain(&mut enc.bias)
            .zip(payload[HEADER..].chunks_exact(4))
        {
            *p = f32::from_le_bytes(word.try_into().unwrap());
        }
        self.validate_head(&mut next.reader)?;
        self.current = next;
        self.previous = None;
        self.pending.clear();
        Ok(())
    }
}

#[test]
fn packed_gradient_includes_bias() {
    // Two frames, two channels, three classes.
    assert_eq!(
        head_gradient(&[1., 2., -3., 0.], &[1., 0., 2., 0., 4., -1.], 2, 3),
        [1., -12., 5., 2., 0., 4., 1., 4., 1.]
    );
}
