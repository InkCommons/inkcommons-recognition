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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    ink: Option<Input>,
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

    fn request(&self) -> Result<(Option<Input>, Options, BeamOptions<'_>), String> {
        let settings: Request = read_request()?;
        let mut options = Options::default();
        if let Some(tags) = settings.languages {
            options.languages = tags;
        }
        if let Some(limit) = settings.max_candidates {
            options.max_candidates = limit;
        }
        let mut beam = BeamOptions {
            lexicon: self.lexicon.as_ref(),
            lm: self.lm.as_ref(),
            ..Default::default()
        };
        if settings.greedy {
            if self.lexicon.is_some() || self.lm.is_some() {
                return Err("greedy decoding requires a model without language resources".into());
            }
            beam.width = 1;
        }
        Ok((settings.ink, options, beam))
    }

    fn recognize(&self) -> Result<Vec<u8>, String> {
        let (input, options, beam) = self.request()?;
        let ink = match input.ok_or("missing ink")? {
            Input::Flat(flat) => flat.ink()?,
            Input::Inkml(xml) => inkcommons_inkml::read(&xml).map_err(|e| e.to_string())?.ink,
        };
        snapshot(self.model.recognize_with_beam(&ink, &options, beam))
    }
}

// The immutable model and sidecars live for this instance. Sessions borrow
// only these resources and own their settings, ink and cached frame scores.
static ENGINE: OnceLock<Engine> = OnceLock::new();

struct Session {
    line: IncrementalRecognizer<'static>,
    beam: BeamOptions<'static>,
}

#[derive(Default)]
struct Sessions {
    last_id: u32,
    open: Vec<(u32, Session)>,
}

impl Sessions {
    fn insert(&mut self, session: Session) -> Result<u32, String> {
        // Never let an old handle address a new line, even after overflow.
        self.last_id = self.last_id.checked_add(1).ok_or("session IDs exhausted")?;
        self.open.push((self.last_id, session));
        Ok(self.last_id)
    }

    fn index(&self, id: u32) -> Result<usize, String> {
        self.open
            .iter()
            .position(|(key, _)| *key == id)
            .ok_or_else(|| "unknown or disposed session".into())
    }

    fn take(&mut self, id: u32) -> Result<Session, String> {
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
    static SESSIONS: RefCell<Sessions> = RefCell::default();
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
    reply(engine().and_then(Engine::recognize))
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

#[cfg(feature = "writer-probe")]
mod writer {
    use super::*;
    use inkcommons_recognizer::WriterProbe;

    thread_local! {
        static PROBE: RefCell<Option<WriterProbe>> = const { RefCell::new(None) };
    }

    #[no_mangle]
    pub extern "C" fn writer_init(size: usize) -> u32 {
        reply((|| {
            let bytes = BUFFER.take();
            let (weights, alphabet) = bytes.split_at_checked(size).ok_or("bad size")?;
            let model = CtcRecognizer::from_bytes(weights, alphabet).map_err(|e| e.to_string())?;
            PROBE.set(Some(WriterProbe::new(model)?));
            Ok(b"null".to_vec())
        })())
    }

    #[no_mangle]
    pub extern "C" fn writer_step() -> u32 {
        reply(PROBE.with_borrow_mut(|probe| {
            let bytes = BUFFER.take();
            let xml = std::str::from_utf8(&bytes).map_err(|_| "invalid UTF-8")?;
            let doc = inkcommons_inkml::read(xml).map_err(|e| e.to_string())?;
            let truth = doc.annotation("truth").ok_or("missing truth")?;
            let result = probe.as_mut().ok_or("no probe")?.step(&doc.ink, truth)?;
            serde_json::to_vec(&result).map_err(|e| e.to_string())
        }))
    }
}
