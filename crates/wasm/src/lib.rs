//! One recognizer per WebAssembly instance. See ../README.md for the ABI.
use inkcommons_recognizer::decode::{BeamOptions, LanguageModel, Lexicon};
use inkcommons_recognizer::{
    CtcRecognizer, Error, IncrementalRecognizer, Ink, Options, Point, Recognition, Stroke,
};
use serde::Deserialize;
use std::cell::RefCell;
use std::sync::OnceLock;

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
    fn validate(&self) -> Result<(), &'static str> {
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
        Ok(())
    }

    fn stroke(&self, range: std::ops::Range<usize>) -> Stroke {
        Stroke {
            points: range
                .map(|i| Point {
                    x: self.x[i],
                    y: self.y[i],
                    t: self.t.as_ref().and_then(|v| v[i]),
                    pressure: self.pressure.as_ref().and_then(|v| v[i]),
                })
                .collect(),
        }
    }

    fn ink(self) -> Result<Ink, &'static str> {
        self.validate()?;
        let strokes = self
            .offsets
            .windows(2)
            .map(|w| self.stroke(w[0]..w[1]))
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

impl Input {
    fn ink(self) -> Result<Ink, String> {
        match self {
            Self::Flat(flat) => Ok(flat.ink()?),
            Self::Inkml(xml) => Ok(inkcommons_inkml::read(&xml).map_err(|e| e.to_string())?.ink),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    ink: Option<Input>,
    languages: Option<Vec<String>>,
    max_candidates: Option<usize>,
    #[serde(default)]
    greedy: bool,
    beam_width: Option<usize>,
    lm_order: Option<usize>,
    lm_weight: Option<f32>,
    word_bonus: Option<f32>,
    char_bonus: Option<f32>,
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

    fn beam(&self, settings: &Request) -> Result<BeamOptions<'_>, &'static str> {
        let lm_options = settings.lm_order.is_some() || settings.lm_weight.is_some();
        if settings.greedy {
            if self.lexicon.is_some() || self.lm.is_some() {
                return Err("greedy decoding requires a model without language resources");
            }
            if lm_options
                || settings.beam_width.is_some()
                || settings.word_bonus.is_some()
                || settings.char_bonus.is_some()
            {
                return Err("greedy decoding cannot be combined with beam options");
            }
            return Ok(BeamOptions {
                width: 1,
                ..Default::default()
            });
        }
        // Use the research preview settings only with a character LM.
        let defaults = if self.lm.is_some() {
            BeamOptions {
                width: 4,
                lm_order: 4,
                lm_weight: 0.35,
                word_bonus: 1.5,
                char_bonus: 1.0,
                ..Default::default()
            }
        } else {
            if lm_options {
                return Err("lmOrder and lmWeight require a loaded LM");
            }
            BeamOptions::default()
        };
        let beam = BeamOptions {
            lexicon: self.lexicon.as_ref(),
            lm: self.lm.as_ref(),
            width: settings.beam_width.unwrap_or(defaults.width),
            lm_order: settings.lm_order.unwrap_or(defaults.lm_order),
            lm_weight: settings.lm_weight.unwrap_or(defaults.lm_weight),
            word_bonus: settings.word_bonus.unwrap_or(defaults.word_bonus),
            char_bonus: settings.char_bonus.unwrap_or(defaults.char_bonus),
            ..defaults
        };
        if !(2..=256).contains(&beam.width) {
            return Err("beamWidth must be between 2 and 256");
        }
        if self.lm.is_some() && !(1..=6).contains(&beam.lm_order) {
            return Err("lmOrder must be between 1 and 6");
        }
        beam.validate()?;
        Ok(beam)
    }

    fn request(&self) -> Result<(Option<Input>, Options, BeamOptions<'_>), String> {
        let settings: Request = read_request()?;
        let beam = self.beam(&settings)?;
        let mut options = Options::default();
        if let Some(tags) = settings.languages {
            options.languages = tags;
        }
        if let Some(limit) = settings.max_candidates {
            options.max_candidates = limit;
        }
        Ok((settings.ink, options, beam))
    }

    fn recognize(&self, reader: &CtcRecognizer) -> Result<Vec<u8>, String> {
        let (input, options, beam) = self.request()?;
        let ink = input.ok_or("missing ink")?.ink()?;
        snapshot(reader.recognize_with_beam(&ink, &options, beam))
    }
}

// The immutable model and sidecars live for this instance. Sessions borrow
// only these resources and own their settings, ink and cached frame scores.
static ENGINE: OnceLock<Engine> = OnceLock::new();

struct Session {
    line: IncrementalRecognizer<'static>,
    beam: BeamOptions<'static>,
}

struct Sessions<T> {
    last_id: u32,
    open: Vec<(u32, T)>,
}

impl<T> Sessions<T> {
    const fn new() -> Self {
        Self {
            last_id: 0,
            open: Vec::new(),
        }
    }

    fn next_id(&mut self) -> Result<u32, String> {
        // Never let an old handle address a new session, even after overflow.
        self.last_id = self.last_id.checked_add(1).ok_or("session IDs exhausted")?;
        Ok(self.last_id)
    }

    fn insert(&mut self, session: T) -> Result<u32, String> {
        let id = self.next_id()?;
        self.open.push((id, session));
        Ok(id)
    }

    fn index(&self, id: u32) -> Result<usize, String> {
        self.open
            .iter()
            .position(|(key, _)| *key == id)
            .ok_or_else(|| "unknown or disposed session".into())
    }

    fn take(&mut self, id: u32) -> Result<T, String> {
        let index = self.index(id)?;
        let (_, session) = self.open.swap_remove(index);
        if self.open.is_empty() {
            self.open.shrink_to_fit();
        }
        Ok(session)
    }
}

// The host only writes into a Rust-owned buffer. No host pointers or
// capacities cross back into Rust. Consuming the input releases model bytes.
thread_local! {
    static BUFFER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static SESSIONS: RefCell<Sessions<Session>> = const { RefCell::new(Sessions::new()) };
}

fn engine() -> Result<&'static Engine, String> {
    ENGINE.get().ok_or_else(|| "no model loaded".into())
}

fn read_request<T: serde::de::DeserializeOwned>() -> Result<T, String> {
    serde_json::from_slice(&BUFFER.take()).map_err(|e| e.to_string())
}

fn snapshot(result: Result<Recognition, Error>) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&result.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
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
    reply(
        Engine::load(&BUFFER.take(), weights, alphabet, lexicon).and_then(|engine| {
            ENGINE.set(engine).map_err(|_| "model already loaded")?;
            Ok(Vec::new())
        }),
    )
}

#[no_mangle]
pub extern "C" fn recognize() -> u32 {
    reply(engine().and_then(|e| e.recognize(&e.model)))
}

#[no_mangle]
pub extern "C" fn session_create() -> u32 {
    reply(SESSIONS.with_borrow_mut(|sessions| {
        let engine = engine()?;
        let (input, options, beam) = engine.request()?;
        if input.is_some() {
            return Err("a session must start without ink".into());
        }
        let line = IncrementalRecognizer::new(&engine.model, &options);
        let id = sessions.insert(Session { line, beam })?;
        Ok(id.to_string().into_bytes())
    }))
}

fn with_session(
    id: u32,
    f: impl FnOnce(&mut IncrementalRecognizer) -> Result<Vec<u8>, String>,
) -> u32 {
    reply(SESSIONS.with_borrow_mut(|sessions| {
        let index = sessions.index(id)?;
        f(&mut sessions.open[index].1.line)
    }))
}

#[no_mangle]
pub extern "C" fn session_add(id: u32) -> u32 {
    with_session(id, |line| {
        let flat: Flat = read_request()?;
        if flat.offsets.len() != 2 {
            return Err("expected exactly one stroke".into());
        }
        flat.validate()?;
        line.add_stroke(flat.stroke(0..flat.x.len()));
        Ok(Vec::new())
    })
}

#[no_mangle]
pub extern "C" fn session_undo(id: u32) -> u32 {
    with_session(id, |line| {
        Ok(line.undo().is_some().to_string().into_bytes())
    })
}

#[no_mangle]
pub extern "C" fn session_preview(id: u32) -> u32 {
    with_session(id, |line| snapshot(line.partial()))
}

#[no_mangle]
pub extern "C" fn session_finish(id: u32) -> u32 {
    reply(SESSIONS.with_borrow_mut(|sessions| {
        let session = sessions.take(id)?;
        snapshot(session.line.finish_with_beam(session.beam))
    }))
}

#[no_mangle]
pub extern "C" fn session_dispose(id: u32) -> u32 {
    reply(SESSIONS.with_borrow_mut(|sessions| {
        sessions.take(id)?;
        Ok(Vec::new())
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

// Exercise the Rust analyser from the browser without changing the shipped
// line package. See js/pages.mjs and the M5.2 report.
#[cfg(feature = "page-probe")]
#[no_mangle]
pub extern "C" fn analyze_page() -> u32 {
    use inkcommons_recognizer::page::{self, PageOptions, Ruling};
    #[derive(Deserialize)]
    struct Page {
        flat: Flat,
        ruling: Option<Ruling>,
    }
    reply(read_request::<Page>().and_then(|input| {
        let options = PageOptions {
            ruling: input.ruling,
            ..Default::default()
        };
        let layout = page::analyze_page(&input.flat.ink()?, options).map_err(|e| e.to_string())?;
        serde_json::to_vec(&layout).map_err(|e| e.to_string())
    }))
}

mod writer;
