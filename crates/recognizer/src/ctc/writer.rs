//! Private M5.1a timing probe. One word per update, no decoder or persistence.
use super::CtcRecognizer;
use crate::{preprocess::preprocess, Ink};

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

/// Private timing harness for the preview only. Never used for recognition.
pub struct WriterProbe {
    model: CtcRecognizer,
    moments: Vec<[f32; 2]>,
    step: i32,
}

impl WriterProbe {
    pub fn new(model: CtcRecognizer) -> Result<Self, &'static str> {
        let enc = &model.encoder;
        if enc.hidden != 64 || enc.bias.len() != 126 || enc.layers.len() != 3 {
            return Err("expected preview dimensions");
        }
        Ok(Self {
            moments: vec![[0.; 2]; enc.weight.len() + enc.bias.len()],
            model,
            step: 0,
        })
    }

    pub fn step(&mut self, ink: &Ink, text: &str) -> Result<(usize, f64), &'static str> {
        if text.is_empty() || text.chars().count() > 64 || self.step >= 100 {
            return Err("outside word probe limits");
        }
        let alphabet = &self.model.alphabet;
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
        let rows = preprocess(ink, self.model.config)
            .map_err(|_| "invalid ink")?
            .rows;
        if rows.len() > 512 {
            return Err("too many frames");
        }
        let enc = &mut self.model.encoder;
        let (mut scores, hidden) = enc.forward(&rows)?;
        let classes = enc.bias.len();
        let loss = ctc(&mut scores, classes, alphabet.blank(), &target)?;
        let grad = head_gradient(&hidden, &scores, 2 * enc.hidden, classes);
        self.step += 1;
        let b1 = 1. - 0.9f32.powi(self.step);
        let b2 = 1. - 0.999f32.powi(self.step);
        let params = enc.weight.iter_mut().chain(&mut enc.bias);
        for ((p, [m, v]), g) in params.zip(&mut self.moments).zip(grad) {
            *m = 0.9 * *m + 0.1 * g;
            *v = 0.999 * *v + 0.001 * g * g;
            *p -= 0.003 * (*m / b1) / ((*v / b2).sqrt() + 1e-8);
        }
        Ok((rows.len(), loss))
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
