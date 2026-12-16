//! Single-line CPU inference benchmark. Each binary links one backend.
use safetensors::{Dtype, SafeTensors};

#[cfg(feature = "bilstm")]
#[path = "bilstm/mod.rs"]
mod network;
#[cfg(not(feature = "bilstm"))]
#[path = "conv.rs"]
mod network;
#[cfg(not(target_arch = "wasm32"))]
pub use network::weights;
use network::CLASSES;

const POINTS: usize = 500;
pub const LOGITS: usize = POINTS * CLASSES;

// Xorshift32 with dyadic samples for reproducible f32 input and weights.
fn samples(mut seed: u32) -> impl Iterator<Item = f32> {
    std::iter::from_fn(move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        Some(((seed >> 27) as f32 - 16.0) / 64.0)
    })
}

// Greedy CTC: collapse adjacent repeats before removing blank (class 0).
pub fn decode(logits: &[f32]) -> Vec<u8> {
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

fn read(tensors: &SafeTensors, name: &str, shape: &[usize]) -> Vec<f32> {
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
}

pub struct Line(Box<dyn Fn() -> Vec<f32>>);

impl Line {
    pub fn load(bytes: &[u8]) -> Self {
        network::load(&SafeTensors::deserialize(bytes).unwrap())
    }

    pub fn logits(&self) -> Vec<f32> {
        let logits = (self.0)();
        assert_eq!(logits.len(), LOGITS);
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
        static DUMP: OnceCell<Vec<f32>> = const { OnceCell::new() };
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

    // Only the separate parity process retains a copy of the output.
    #[no_mangle]
    pub extern "C" fn logit_count() -> usize {
        super::LOGITS
    }

    #[no_mangle]
    pub extern "C" fn dump() -> *const f32 {
        DUMP.with(|data| {
            data.get_or_init(|| LINE.with(|cell| cell.get().unwrap().logits()))
                .as_ptr()
        })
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
        #[cfg(not(feature = "bilstm"))]
        {
            assert_eq!(line.verify(), 0x6b231a1a);
            assert_eq!(line.run(), 0xf962781b);
        }
        #[cfg(feature = "bilstm")]
        {
            let first = line.run();
            assert_eq!(first, 0x51135ff0);
            assert_eq!(line.run(), first, "states must reset for each line");
        }
    }
}
