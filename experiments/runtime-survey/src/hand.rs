use super::{Forward, CLASSES, HIDDEN, POINTS, WIDTH};

fn linear<const N: usize>(input: &[f32], weights: &[f32]) -> [f32; N] {
    let mut out = [0.0; N];
    for (&x, row) in input.iter().zip(weights.as_chunks::<N>().0) {
        for (y, &w) in out.iter_mut().zip(row) {
            *y += x * w;
        }
    }
    out
}

pub fn model(kernel: Vec<f32>, head: Vec<f32>) -> Forward {
    Box::new(move |patches| {
        let mut logits = Vec::with_capacity(POINTS * CLASSES);
        for patch in patches.as_chunks::<WIDTH>().0 {
            let hidden = linear::<HIDDEN>(patch, &kernel).map(|x| x.max(0.0));
            logits.extend(linear::<CLASSES>(&hidden, &head));
        }
        logits
    })
}
