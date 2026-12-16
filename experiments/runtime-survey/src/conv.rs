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

const FEATURES: usize = 4;
const WIDTH: usize = 5 * FEATURES;
const HIDDEN: usize = 64;
pub const CLASSES: usize = 64;
type Forward = Box<dyn Fn(Vec<f32>) -> Vec<f32>>;

#[cfg(not(target_arch = "wasm32"))]
pub fn weights() -> Vec<u8> {
    use safetensors::{tensor::TensorView, Dtype};
    let mut rng = samples(7);
    let mut bytes = |n| {
        rng.by_ref()
            .take(n)
            .flat_map(f32::to_le_bytes)
            .collect::<Vec<_>>()
    };
    let kernel = bytes(WIDTH * HIDDEN);
    let head = bytes(HIDDEN * CLASSES);
    safetensors::serialize(
        [
            (
                "kernel",
                TensorView::new(Dtype::F32, vec![WIDTH, HIDDEN], &kernel).unwrap(),
            ),
            (
                "head",
                TensorView::new(Dtype::F32, vec![HIDDEN, CLASSES], &head).unwrap(),
            ),
        ],
        None,
    )
    .unwrap()
}

pub fn load(tensors: &SafeTensors) -> Line {
    let forward = backend::model(
        read(tensors, "kernel", &[WIDTH, HIDDEN]),
        read(tensors, "head", &[HIDDEN, CLASSES]),
    );
    let mut padded = vec![0.; (POINTS + 4) * FEATURES];
    for (x, value) in padded[2 * FEATURES..(POINTS + 2) * FEATURES]
        .iter_mut()
        .zip(samples(11))
    {
        *x = value;
    }
    Line(Box::new(move || {
        // Lower a stride-one temporal convolution to a matrix of overlapping patches.
        let mut patches = Vec::with_capacity(POINTS * WIDTH);
        for window in padded.windows(WIDTH).step_by(FEATURES) {
            patches.extend_from_slice(window);
        }
        forward(patches)
    }))
}
