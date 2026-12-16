use super::{scan, GATES, H, POINTS};

fn add_product<const N: usize>(y: &mut [f32; N], x: &[f32], weights: &[f32]) {
    for (&value, row) in x.iter().zip(weights.as_chunks::<N>().0) {
        for (dst, w) in y.iter_mut().zip(row) {
            *dst += value * w;
        }
    }
}

pub fn affine<const N: usize>(weights: Vec<f32>, bias: Vec<f32>) -> impl Fn(&[f32]) -> Vec<f32> {
    let bias: [f32; N] = bias.try_into().unwrap();
    move |xs| {
        let mut out = Vec::with_capacity(POINTS * N);
        for x in xs.chunks_exact(weights.len() / N) {
            let mut y = bias;
            add_product(&mut y, x, &weights);
            out.extend(y);
        }
        out
    }
}

pub fn recurrent(weights: Vec<f32>) -> impl Fn(&[f32], bool, &mut [f32]) {
    let sigmoid = |x: f32| 1. / (1. + (-x).exp());
    move |xs, backward, output| {
        let mut h = [0.; H];
        let mut c = [0.; H];
        scan(xs, backward, output, |x, dst| {
            let mut g: [f32; GATES] = x.try_into().unwrap();
            add_product(&mut g, &h, &weights);
            for j in 0..H {
                c[j] = sigmoid(g[H + j]) * c[j] + sigmoid(g[j]) * g[2 * H + j].tanh();
                h[j] = sigmoid(g[3 * H + j]) * c[j].tanh();
            }
            dst.copy_from_slice(&h);
        });
    }
}
