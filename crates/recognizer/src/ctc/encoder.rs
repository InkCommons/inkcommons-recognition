//! Packed matrices have contiguous output weights for each input channel.
pub(super) struct Direction {
    pub wi: Vec<f32>,
    pub wh: Vec<f32>,
    pub bias: Vec<f32>,
}

#[derive(Clone)]
pub(super) struct Encoder {
    pub layers: std::sync::Arc<[[Direction; 2]]>,
    pub hidden: usize,
    pub weight: Vec<f32>,
    pub bias: Vec<f32>,
}

pub(crate) fn add_product(y: &mut [f32], x: &[f32], weights: &[f32]) {
    for (&value, row) in x.iter().zip(weights.chunks_exact(y.len())) {
        for (dst, w) in y.iter_mut().zip(row) {
            *dst += value * w;
        }
    }
}

impl Direction {
    fn scan(&self, input: &[f32], output: &mut [f32], backward: bool) -> Result<(), &'static str> {
        let n = self.bias.len() / 4;
        let width = self.wi.len() / self.bias.len();
        let frames = input.len() / width;
        let mut h = vec![0.; n];
        let mut c = vec![0.; n];
        let mut gates = vec![0.; 4 * n];
        let sigmoid = |x: f32| 1. / (1. + (-x).exp());
        for k in 0..frames {
            let t = if backward { frames - 1 - k } else { k };
            gates.copy_from_slice(&self.bias);
            add_product(&mut gates, &input[t * width..(t + 1) * width], &self.wi);
            add_product(&mut gates, &h, &self.wh);
            if !gates.iter().all(|v| v.is_finite()) {
                return Err("non-finite LSTM projection");
            }
            // Flux LSTMCell uses input, forget, candidate, output blocks.
            for j in 0..n {
                c[j] = sigmoid(gates[n + j]) * c[j] + sigmoid(gates[j]) * gates[2 * n + j].tanh();
                h[j] = sigmoid(gates[3 * n + j]) * c[j].tanh();
            }
            let start = (2 * t + usize::from(backward)) * n;
            output[start..start + n].copy_from_slice(&h);
        }
        Ok(())
    }
}

impl Encoder {
    pub fn logits(&self, rows: &[[f32; 3]]) -> Result<Vec<f32>, &'static str> {
        Ok(self.forward(rows)?.0)
    }

    pub(super) fn forward(&self, rows: &[[f32; 3]]) -> Result<(Vec<f32>, Vec<f32>), &'static str> {
        let width = 2 * self.hidden;
        let classes = self.bias.len();
        // Bound each activation buffer to 64 MiB, including on wasm32.
        if rows.len() > (1 << 24) / width.max(classes) {
            return Err("line too large for encoder");
        }
        if !rows.as_flattened().iter().all(|v| v.is_finite()) {
            return Err("non-finite input frame");
        }
        let mut prev = Vec::new();
        let mut next = Vec::new();
        for (i, [forward, backward]) in self.layers.iter().enumerate() {
            let input = if i == 0 { rows.as_flattened() } else { &prev };
            next.resize(rows.len() * width, 0.);
            forward.scan(input, &mut next, false)?;
            backward.scan(input, &mut next, true)?;
            std::mem::swap(&mut prev, &mut next);
        }
        next.resize(rows.len() * classes, 0.);
        for (x, y) in prev.chunks_exact(width).zip(next.chunks_exact_mut(classes)) {
            y.copy_from_slice(&self.bias);
            add_product(y, x, &self.weight);
        }
        if !next.iter().all(|v| v.is_finite()) {
            return Err("non-finite output logits");
        }
        Ok((next, prev))
    }
}
