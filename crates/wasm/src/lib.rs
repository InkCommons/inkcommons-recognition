//! One recognizer per WebAssembly instance. See ../README.md for the ABI.
use inkcommons_recognizer::decode::{BeamOptions, LanguageModel, Lexicon};
use inkcommons_recognizer::{CtcRecognizer, Ink, Options, Point, Stroke};
use serde::Deserialize;
use std::cell::{OnceCell, RefCell};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Flat {
    x: Vec<f32>,
    y: Vec<f32>,
    t: Option<Vec<Option<f32>>>,
    pressure: Option<Vec<Option<f32>>>,
    offsets: Vec<usize>,
}

impl Flat {
    fn ink(self) -> Result<Ink, &'static str> {
        let n = self.x.len();
        if self.y.len() != n {
            return Err("unequal coordinate lengths");
        }
        for channel in [self.t.as_ref(), self.pressure.as_ref()]
            .into_iter()
            .flatten()
        {
            if channel.len() != n || channel.iter().flatten().any(|v| !v.is_finite()) {
                return Err("invalid time or pressure channel");
            }
        }
        if self.offsets.first() != Some(&0)
            || self.offsets.last() != Some(&n)
            || !self.offsets.is_sorted()
        {
            return Err("invalid stroke offsets");
        }
        let strokes = self
            .offsets
            .windows(2)
            .map(|w| Stroke {
                points: (w[0]..w[1])
                    .map(|i| Point {
                        x: self.x[i],
                        y: self.y[i],
                        t: self.t.as_ref().and_then(|v| v[i]),
                        pressure: self.pressure.as_ref().and_then(|v| v[i]),
                    })
                    .collect(),
            })
            .collect();
        Ok(Ink { strokes })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Input {
    Flat(Flat),
    Inkml(String),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    ink: Input,
    languages: Option<Vec<String>>,
    max_candidates: Option<usize>,
    #[serde(default)]
    greedy: bool,
}

struct Engine {
    model: CtcRecognizer,
    lexicon: Option<Lexicon>,
    lm: Option<LanguageModel>,
}

impl Engine {
    fn load(bytes: &[u8], weights: usize, alphabet: usize, lexicon: usize) -> Result<Self, String> {
        let (weights, rest) = bytes
            .split_at_checked(weights)
            .ok_or("invalid weights length")?;
        let (alphabet, rest) = rest
            .split_at_checked(alphabet)
            .ok_or("invalid alphabet length")?;
        let (words, lm) = rest
            .split_at_checked(lexicon)
            .ok_or("invalid lexicon length")?;
        Ok(Self {
            model: CtcRecognizer::from_bytes(weights, alphabet).map_err(|e| e.to_string())?,
            lexicon: if words.is_empty() {
                None
            } else {
                Some(Lexicon::new(
                    std::str::from_utf8(words)
                        .map_err(|_| "invalid lexicon UTF-8")?
                        .lines(),
                )?)
            },
            lm: if lm.is_empty() {
                None
            } else {
                Some(LanguageModel::from_bytes(lm)?)
            },
        })
    }

    fn recognize(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        let request: Request = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let ink = match request.ink {
            Input::Flat(flat) => flat.ink()?,
            Input::Inkml(xml) => inkcommons_inkml::read(&xml).map_err(|e| e.to_string())?.ink,
        };
        let mut options = Options::default();
        if let Some(tags) = request.languages {
            options.languages = tags;
        }
        if let Some(limit) = request.max_candidates {
            options.max_candidates = limit;
        }
        let result = if request.greedy {
            if self.lexicon.is_some() || self.lm.is_some() {
                return Err("greedy decoding requires a model without language resources".into());
            }
            self.model.recognize_greedy(&ink, &options)
        } else {
            self.model.recognize_with_beam(
                &ink,
                &options,
                BeamOptions {
                    lexicon: self.lexicon.as_ref(),
                    lm: self.lm.as_ref(),
                    ..Default::default()
                },
            )
        }
        .map_err(|e| e.to_string())?;
        serde_json::to_vec(&result).map_err(|e| e.to_string())
    }
}

// The host only writes into a Rust-owned buffer. No host pointers or
// capacities cross back into Rust. Consuming the input releases model bytes.
thread_local! {
    static BUFFER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static ENGINE: OnceCell<Engine> = const { OnceCell::new() };
}

#[no_mangle]
pub extern "C" fn reserve(len: usize) -> *mut u8 {
    BUFFER.with_borrow_mut(|b| {
        b.clear();
        if b.try_reserve_exact(len).is_err() {
            return std::ptr::null_mut();
        }
        b.resize(len, 0);
        b.as_mut_ptr()
    })
}

fn reply(result: Result<Vec<u8>, String>) -> u32 {
    let (status, bytes) = match result {
        Ok(bytes) => (0, bytes),
        Err(message) => (1, message.into_bytes()),
    };
    BUFFER.set(bytes);
    status
}

#[no_mangle]
pub extern "C" fn load(weights: usize, alphabet: usize, lexicon: usize) -> u32 {
    reply(ENGINE.with(|slot| {
        let engine = Engine::load(&BUFFER.take(), weights, alphabet, lexicon)?;
        slot.set(engine).map_err(|_| "model already loaded")?;
        Ok(Vec::new())
    }))
}

#[no_mangle]
pub extern "C" fn recognize() -> u32 {
    reply(ENGINE.with(|slot| {
        slot.get()
            .ok_or("no model loaded")?
            .recognize(&BUFFER.take())
    }))
}

#[no_mangle]
pub extern "C" fn output_ptr() -> *const u8 {
    BUFFER.with_borrow(|b| b.as_ptr())
}

#[no_mangle]
pub extern "C" fn output_len() -> usize {
    BUFFER.with_borrow(|b| b.len())
}
