use super::{read, samples, Line, SafeTensors, POINTS};

#[cfg(feature = "burn")]
#[path = "burn.rs"]
mod backend;
#[cfg(feature = "candle")]
#[path = "candle.rs"]
mod backend;
#[cfg(feature = "tract")]
#[path = "tract.rs"]
mod backend;
#[cfg(not(any(feature = "burn", feature = "candle", feature = "tract")))]
#[path = "hand.rs"]
mod backend;

const H: usize = 64;
const GATES: usize = 4 * H;
const WIDTHS: [usize; 3] = [3, 2 * H, 2 * H];
pub const CLASSES: usize = 160;

#[cfg(not(target_arch = "wasm32"))]
pub fn weights() -> Vec<u8> {
    use safetensors::{tensor::TensorView, Dtype};
    let mut rng = samples(7).map(|x| (x + 1.0 / 128.0) * 0.5);
    let mut tensors = Vec::new();
    let mut add = |name: String, shape: Vec<usize>, scale: f32| {
        let data = rng
            .by_ref()
            .take(shape.iter().product())
            .map(|x| x * scale)
            .flat_map(f32::to_le_bytes)
            .collect::<Vec<_>>();
        tensors.push((name, shape, data));
    };
    for (layer, width) in WIDTHS.into_iter().enumerate() {
        for dir in ["forward", "backward"] {
            let prefix = format!("{layer}.{dir}");
            // Keep the three-channel input visible through the stack and avoid
            // a bias-dominated constant CTC path with these untrained weights.
            add(
                format!("{prefix}.Wi"),
                vec![GATES, width],
                if layer == 0 { 4. } else { 1. },
            );
            add(format!("{prefix}.Wh"), vec![GATES, H], 1.);
            add(format!("{prefix}.bias"), vec![GATES], 1. / 64.);
        }
    }
    add("head.weight".into(), vec![CLASSES, 2 * H], 1.);
    add("head.bias".into(), vec![CLASSES], 1. / 64.);
    let views = tensors.iter().map(|(name, shape, data)| {
        (
            name,
            TensorView::new(Dtype::F32, shape.clone(), data).unwrap(),
        )
    });
    safetensors::serialize(views, None).unwrap()
}

// Safetensors stores logical Flux [out, in] arrays in row-major order.
// Pack once for row-vector products. Only tract expects IOFC instead of IFCO.
fn pack(data: Vec<f32>, rows: usize, cols: usize) -> Vec<f32> {
    let mut packed = vec![0.; data.len()];
    for row in 0..rows {
        let src = if cfg!(feature = "tract") && rows == GATES {
            [0, 3, 1, 2][row / H] * H + row % H
        } else {
            row
        };
        for col in 0..cols {
            packed[col * rows + row] = data[src * cols + col];
        }
    }
    packed
}

fn direction(
    tensors: &SafeTensors,
    layer: usize,
    dir: &str,
    width: usize,
) -> impl Fn(&[f32], &mut [f32]) {
    let matrix = |key, cols| {
        pack(
            read(tensors, &format!("{layer}.{dir}.{key}"), &[GATES, cols]),
            GATES,
            cols,
        )
    };
    let bias = read(tensors, &format!("{layer}.{dir}.bias"), &[GATES]);
    let input = backend::affine::<GATES>(matrix("Wi", width), pack(bias, GATES, 1));
    let recurrent = backend::recurrent(matrix("Wh", H));
    let backward = dir == "backward";
    move |xs, out| recurrent(&input(xs), backward, out)
}

// Each step writes to its original time index, including on the backward pass.
fn scan(
    gates: &[f32],
    backward: bool,
    output: &mut [f32],
    mut step: impl FnMut(&[f32], &mut [f32]),
) {
    let start = if backward { H } else { 0 };
    for k in 0..POINTS {
        let t = if backward { POINTS - 1 - k } else { k };
        let j = 2 * H * t + start;
        step(&gates[GATES * t..GATES * (t + 1)], &mut output[j..j + H]);
    }
}

pub fn load(tensors: &SafeTensors) -> Line {
    let layers: Vec<_> = WIDTHS
        .into_iter()
        .enumerate()
        .map(|(layer, width)| {
            [
                direction(tensors, layer, "forward", width),
                direction(tensors, layer, "backward", width),
            ]
        })
        .collect();
    let head = backend::affine::<CLASSES>(
        pack(
            read(tensors, "head.weight", &[CLASSES, 2 * H]),
            CLASSES,
            2 * H,
        ),
        read(tensors, "head.bias", &[CLASSES]),
    );
    let mut rng = samples(11);
    let mut features = Vec::with_capacity(3 * POINTS);
    for t in 0..POINTS {
        let dx = rng.next().unwrap();
        let dy = rng.next().unwrap();
        features.extend(if t == 0 {
            [0., 0., 1.]
        } else {
            [dx, dy, (t % 25 == 0) as u8 as f32]
        });
    }
    Line(Box::new(move || {
        let mut xs = features.clone();
        for layer in &layers {
            let mut out = vec![0.; POINTS * 2 * H];
            for dir in layer {
                dir(&xs, &mut out);
            }
            xs = out;
        }
        head(&xs)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flux_layout_and_backward_alignment() {
        let bytes = weights();
        let tensors = SafeTensors::deserialize(&bytes).unwrap();
        assert_eq!(tensors.len(), 20);
        assert_eq!(
            tensors
                .tensors()
                .iter()
                .map(|(_, t)| t.data().len())
                .sum::<usize>(),
            253_088 * 4
        );

        // Independent row-major equations for the first two reverse steps.
        // This checks the packing of Wi, Wh and bias, including tract's permutation.
        let wi = read(&tensors, "0.backward.Wi", &[GATES, 3]);
        let wh = read(&tensors, "0.backward.Wh", &[GATES, H]);
        let bias = read(&tensors, "0.backward.bias", &[GATES]);
        let xs: Vec<_> = samples(11).take(POINTS * 3).collect();
        let mut output = vec![0.; POINTS * 2 * H];
        direction(&tensors, 0, "backward", 3)(&xs, &mut output);
        let mut h = [0.; H];
        let mut c = [0.; H];
        for t in (POINTS - 2..POINTS).rev() {
            let g: [f32; GATES] = std::array::from_fn(|r| {
                bias[r]
                    + (0..3).map(|k| wi[r * 3 + k] * xs[t * 3 + k]).sum::<f32>()
                    + (0..H).map(|k| wh[r * H + k] * h[k]).sum::<f32>()
            });
            for j in 0..H {
                let sigmoid = |v: f32| 1. / (1. + (-v).exp());
                c[j] = sigmoid(g[H + j]) * c[j] + sigmoid(g[j]) * g[2 * H + j].tanh();
                h[j] = sigmoid(g[3 * H + j]) * c[j].tanh();
                assert_eq!(output[t * 2 * H + j], 0.);
                assert!((output[t * 2 * H + H + j] - h[j]).abs() < 1e-5);
            }
        }
    }
}
