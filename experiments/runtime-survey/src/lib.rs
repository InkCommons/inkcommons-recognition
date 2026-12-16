//! Single-line CPU inference benchmark. Each binary links one backend.
use safetensors::{Dtype, SafeTensors};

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

const POINTS: usize = 500;
const FEATURES: usize = 4;
const WIDTH: usize = 5 * FEATURES;
const HIDDEN: usize = 64;
const CLASSES: usize = 64;
type Forward = Box<dyn Fn(Vec<f32>) -> Vec<f32>>;

// Xorshift32 with dyadic samples so all dot products are exact in f32.
fn samples(mut seed: u32) -> impl Iterator<Item = f32> {
    std::iter::from_fn(move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        Some(((seed >> 27) as f32 - 16.0) / 64.0)
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn weights() -> Vec<u8> {
    use safetensors::tensor::TensorView;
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

// Greedy CTC: collapse adjacent repeats before removing blank (class 0).
fn decode(logits: &[f32]) -> Vec<u8> {
    let mut last = 0;
    let mut tokens = Vec::new();
    for frame in logits.as_chunks::<CLASSES>().0 {
        let mut best = 0;
        for i in 1..CLASSES {
            if frame[i] > frame[best] {
                best = i;
            }
        }
        if best != 0 && best != last {
            tokens.push(best as u8);
        }
        last = best;
    }
    tokens
}

pub struct Line {
    padded: Vec<f32>,
    forward: Forward,
}

impl Line {
    pub fn load(bytes: &[u8]) -> Self {
        let tensors = SafeTensors::deserialize(bytes).unwrap();
        let read = |name, shape: [usize; 2]| {
            let t = tensors.tensor(name).unwrap();
            assert_eq!(t.dtype(), Dtype::F32);
            assert_eq!(t.shape(), shape);
            t.data()
                .as_chunks::<4>()
                .0
                .iter()
                .copied()
                .map(f32::from_le_bytes)
                .collect()
        };
        let forward = backend::model(
            read("kernel", [WIDTH, HIDDEN]),
            read("head", [HIDDEN, CLASSES]),
        );
        let mut padded = vec![0.; (POINTS + 4) * FEATURES];
        for (x, value) in padded[2 * FEATURES..(POINTS + 2) * FEATURES]
            .iter_mut()
            .zip(samples(11))
        {
            *x = value;
        }
        Self { padded, forward }
    }

    fn logits(&self) -> Vec<f32> {
        // Lower a stride-one temporal convolution to a matrix of overlapping patches.
        let mut patches = Vec::with_capacity(POINTS * WIDTH);
        for window in self.padded.windows(WIDTH).step_by(FEATURES) {
            patches.extend_from_slice(window);
        }
        let logits = (self.forward)(patches);
        assert_eq!(logits.len(), POINTS * CLASSES);
        logits
    }

    pub fn run(&self) -> u32 {
        checksum(decode(&self.logits()))
    }

    pub fn verify(&self) -> u32 {
        checksum(self.logits().into_iter().flat_map(f32::to_le_bytes))
    }
}

fn checksum(bytes: impl IntoIterator<Item = u8>) -> u32 {
    bytes.into_iter().fold(0x811c9dc5, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x01000193)
    })
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::Line;
    use std::cell::{OnceCell, RefCell};

    thread_local! {
        static WEIGHTS: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static LINE: OnceCell<Line> = const { OnceCell::new() };
    }

    // The host fills this buffer once before verify() initialises the model.
    #[no_mangle]
    pub extern "C" fn reserve_weights(len: usize) -> *mut u8 {
        WEIGHTS.with_borrow_mut(|b| {
            b.resize(len, 0);
            b.as_mut_ptr()
        })
    }

    #[no_mangle]
    pub extern "C" fn verify() -> u32 {
        LINE.with(|cell| cell.get_or_init(|| Line::load(&WEIGHTS.take())).verify())
    }

    #[no_mangle]
    pub extern "C" fn run() -> u32 {
        LINE.with(|cell| cell.get().unwrap().run())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_separates_repeats() {
        let frames: Vec<_> = [0, 2, 2, 0, 2, 3, 3, 0]
            .into_iter()
            .flat_map(|i| {
                let mut frame = [0.; CLASSES];
                frame[i] = 1.;
                frame
            })
            .collect();
        assert_eq!(decode(&frames), [2, 2, 3]);
    }

    #[test]
    fn round_trip() {
        let bytes = weights();
        assert_eq!(bytes, weights());
        let line = Line::load(&bytes);
        assert_eq!(line.verify(), 0x6b231a1a);
        assert_eq!(line.run(), 0xf962781b);
    }
}
