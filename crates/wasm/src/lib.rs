//! One recognizer per WebAssembly instance. See ../README.md for the ABI.
use inkcommons_recognizer::debug::{DebugRun, RecognitionDebug};
use inkcommons_recognizer::decode::{BeamOptions, LanguageModel, Lexicon, OutputType, SymbolLm};
use inkcommons_recognizer::lines::recognize_lines;
use inkcommons_recognizer::marks::MarkOrder;
use inkcommons_recognizer::{
    CtcRecognizer, Error, IncrementalRecognizer, Ink, Options, Recognition, Tta,
};
use serde::Deserialize;
use std::cell::RefCell;
use std::sync::OnceLock;

mod flat;
use flat::Flat;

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
    mark_order: Option<MarkOrder>,
    output_type: Option<OutputType>,
    /// Test-time augmentation of the final reading (ADR 0051):
    /// `{"variants": 1 | 3 | 5}`, off when absent. Previews ignore it.
    tta: Option<Tta>,
}

struct Engine {
    model: CtcRecognizer,
    lexicon: Option<Lexicon>,
    lm: Option<LanguageModel>,
    math_lm: Option<LanguageModel>,
}

/// Defaults of the maths LM for the output types that use it (M2.7g,
/// ADR 0032): order, weight, word bonus, character bonus. `number` and the
/// types with words never use it.
fn math_defaults(output_type: OutputType) -> Option<BeamOptions<'static>> {
    matches!(
        output_type,
        OutputType::InlineMath | OutputType::Alphanumeric
    )
    .then(|| BeamOptions {
        lm_order: 5,
        lm_weight: 0.35,
        word_bonus: 0.0,
        char_bonus: 0.5,
        ..Default::default()
    })
}

impl Engine {
    fn load(
        bytes: &[u8],
        weights: usize,
        alphabet: usize,
        lexicon: usize,
        math_lm: usize,
    ) -> Result<Self, String> {
        let (weights, rest) = bytes
            .split_at_checked(weights)
            .ok_or("invalid weights length")?;
        let (alphabet, rest) = rest
            .split_at_checked(alphabet)
            .ok_or("invalid alphabet length")?;
        let (words, rest) = rest
            .split_at_checked(lexicon)
            .ok_or("invalid lexicon length")?;
        let (math, lm) = rest
            .split_at_checked(math_lm)
            .ok_or("invalid maths LM length")?;
        Ok(Self {
            math_lm: if math.is_empty() {
                None
            } else {
                Some(LanguageModel::from_bytes(math)?)
            },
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
        // Types for numbers, codes and formulas read no words: the loaded
        // lexicon and LM, and the LM defaults, do not apply to them.
        // inline-math and alphanumeric use the maths LM if one is loaded.
        let output_type = settings.output_type.unwrap_or_default();
        let words = output_type.uses_words();
        let lexicon = self.lexicon.as_ref().filter(|_| words);
        let lm = self.lm.as_ref().filter(|_| words);
        let math = self
            .math_lm
            .as_ref()
            .and_then(|lm| Some((lm, math_defaults(output_type)?)));
        if settings.greedy {
            if lexicon.is_some() || lm.is_some() || math.is_some() {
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
                output_type,
                ..Default::default()
            });
        }
        // Use the research preview settings only with a character LM.
        let defaults = if lm.is_some() {
            BeamOptions {
                width: 4,
                lm_order: 4,
                lm_weight: 0.35,
                word_bonus: 1.5,
                char_bonus: 1.0,
                ..Default::default()
            }
        } else if let Some((_, defaults)) = math {
            defaults
        } else {
            if lm_options {
                return Err(
                    "lmOrder and lmWeight require a loaded LM for the output type \
                     (an LM for auto and text, a maths LM for inline-math and alphanumeric)",
                );
            }
            BeamOptions::default()
        };
        let mut beam = BeamOptions {
            lexicon,
            lm,
            width: settings.beam_width.unwrap_or(defaults.width),
            lm_order: settings.lm_order.unwrap_or(defaults.lm_order),
            lm_weight: settings.lm_weight.unwrap_or(defaults.lm_weight),
            word_bonus: settings.word_bonus.unwrap_or(defaults.word_bonus),
            char_bonus: settings.char_bonus.unwrap_or(defaults.char_bonus),
            output_type,
            ..defaults
        };
        if !(2..=256).contains(&beam.width) {
            return Err("beamWidth must be between 2 and 256");
        }
        if (lm.is_some() || math.is_some()) && !(1..=6).contains(&beam.lm_order) {
            return Err("lmOrder must be between 1 and 6");
        }
        // The maths LM scores every scalar with its own n-grams (ADR 0032).
        if let Some((lm, _)) = math {
            beam.symbol_lm = Some(SymbolLm {
                lm,
                order: beam.lm_order,
                weight: beam.lm_weight,
                word_bonus: beam.word_bonus,
                char_bonus: beam.char_bonus,
                numeric_class: false,
            });
        }
        beam.validate()?;
        Ok(beam)
    }

    fn request(&self) -> Result<(Option<Input>, Options, BeamOptions<'_>, Tta), String> {
        let settings: Request = read_request()?;
        let beam = self.beam(&settings)?;
        let mut options = Options::default();
        if let Some(tags) = settings.languages {
            options.languages = tags;
        }
        if let Some(limit) = settings.max_candidates {
            options.max_candidates = limit;
        }
        if let Some(mode) = settings.mark_order {
            options.mark_order = mode;
        }
        options.output_type = beam.output_type;
        Ok((
            settings.ink,
            options,
            beam,
            settings.tta.unwrap_or_default(),
        ))
    }

    fn recognize(&self, reader: &CtcRecognizer) -> Result<Vec<u8>, String> {
        let (input, options, beam, tta) = self.request()?;
        let ink = input.ok_or("missing ink")?.ink()?;
        snapshot(reader.recognize_tta(&ink, &options, beam, tta))
    }

    /// Split the ink into text lines and read each line with the same
    /// settings: `{ version, lines: [{ strokes, box, slope, result }], text }`.
    fn recognize_multiline(&self, reader: &CtcRecognizer) -> Result<Vec<u8>, String> {
        // Explicit fields: serde's flatten would add tens of kilobytes.
        #[derive(serde::Serialize)]
        struct LineReading<'a> {
            strokes: &'a [u32],
            #[serde(rename = "box")]
            bbox: [f32; 4],
            slope: f32,
            result: &'a Recognition,
        }
        #[derive(serde::Serialize)]
        struct Multiline<'a> {
            version: u32,
            lines: Vec<LineReading<'a>>,
            text: String,
        }
        let (input, options, beam, tta) = self.request()?;
        let ink = input.ok_or("missing ink")?.ink()?;
        let read = recognize_lines(&ink, |line| reader.recognize_tta(line, &options, beam, tta))
            .map_err(|e| e.to_string())?;
        let lines = read
            .lines
            .iter()
            .zip(&read.results)
            .map(|(line, result)| LineReading {
                strokes: &line.strokes,
                bbox: line.bbox,
                slope: line.slope,
                result,
            })
            .collect();
        serde_json::to_vec(&Multiline {
            version: 1,
            lines,
            text: read.text(),
        })
        .map_err(|e| e.to_string())
    }
}

// The immutable model and sidecars live for this instance. Sessions borrow
// only these resources and own their settings, ink and cached frame scores.
static ENGINE: OnceLock<Engine> = OnceLock::new();

struct Session {
    line: IncrementalRecognizer<'static>,
    beam: BeamOptions<'static>,
    tta: Tta,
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

mod buffer;
use buffer::{reply, BUFFER};

thread_local! {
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

// A host built for the three-length ABI omits math_lm, which WebAssembly
// then passes as 0: no maths LM.
#[no_mangle]
pub extern "C" fn load(weights: usize, alphabet: usize, lexicon: usize, math_lm: usize) -> u32 {
    reply(
        Engine::load(&BUFFER.take(), weights, alphabet, lexicon, math_lm).and_then(|engine| {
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
pub extern "C" fn recognize_multiline() -> u32 {
    reply(engine().and_then(|e| e.recognize_multiline(&e.model)))
}

#[no_mangle]
pub extern "C" fn session_create() -> u32 {
    reply(SESSIONS.with_borrow_mut(|sessions| {
        let engine = engine()?;
        let (input, options, beam, tta) = engine.request()?;
        if input.is_some() {
            return Err("a session must start without ink".into());
        }
        let line = IncrementalRecognizer::new(&engine.model, &options);
        let id = sessions.insert(Session { line, beam, tta })?;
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
        snapshot(session.line.finish_with_tta(session.beam, session.tta))
    }))
}

#[no_mangle]
pub extern "C" fn session_dispose(id: u32) -> u32 {
    reply(SESSIONS.with_borrow_mut(|sessions| {
        sessions.take(id)?;
        Ok(Vec::new())
    }))
}

// Exercise the Rust analyser from the browser without changing the shipped
// line package. See js/pages.mjs and the M5.2 report.
#[cfg(feature = "page-probe")]
#[no_mangle]
pub extern "C" fn analyze_page() -> u32 {
    use inkcommons_recognizer::page::{self, Override, PageOptions, Ruling};
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Page {
        flat: Flat,
        ruling: Option<Ruling>,
        // Host stroke IDs and overrides (#324), applied after analysis.
        ids: Option<Vec<u64>>,
        #[serde(default)]
        overrides: Vec<Override>,
    }
    reply(read_request::<Page>().and_then(|input| {
        let options = PageOptions {
            ruling: input.ruling,
            ..Default::default()
        };
        let ink = input.flat.ink()?;
        let mut layout = page::analyze_page(&ink, options).map_err(|e| e.to_string())?;
        if let Some(ids) = input.ids {
            if ids.len() != ink.strokes.len() {
                return Err("expected one ID per stroke".into());
            }
            page::apply_overrides(&mut layout, &ink, &ids, &input.overrides);
        } else if !input.overrides.is_empty() {
            return Err("overrides need stroke IDs".into());
        }
        serde_json::to_vec(&layout).map_err(|e| e.to_string())
    }))
}

// One editable page per instance for the M5.2 latency harness (#325),
// in the optional probe only. Final lines use the batch defaults (width 16)
// without sidecars; changed lines preview greedily. Each request carries
// the whole page and the full override list.
#[cfg(feature = "page-probe")]
mod page_session {
    use super::{engine, read_request, reply, Flat};
    use inkcommons_recognizer::page::{Override, PageOptions, PageRecognizer, Ruling};
    use inkcommons_recognizer::Options;
    use serde::Deserialize;
    use std::cell::RefCell;

    thread_local! {
        static PAGE: RefCell<Option<PageRecognizer<'static>>> = const { RefCell::new(None) };
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Open {
        languages: Option<Vec<String>>,
        max_candidates: Option<usize>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Edit {
        revision: u64,
        flat: Flat,
        ids: Vec<u64>,
        ruling: Option<Ruling>,
        #[serde(default)]
        overrides: Vec<Override>,
    }

    #[no_mangle]
    pub extern "C" fn page_open() -> u32 {
        reply(engine().and_then(|engine| {
            if engine.lexicon.is_some() || engine.lm.is_some() || engine.math_lm.is_some() {
                return Err("the page probe reads without language resources".into());
            }
            let open: Open = read_request()?;
            let mut options = Options::default();
            if let Some(tags) = open.languages {
                options.languages = tags;
            }
            if let Some(limit) = open.max_candidates {
                options.max_candidates = limit;
            }
            PAGE.set(Some(PageRecognizer::new(&engine.model, &options)));
            Ok(Vec::new())
        }))
    }

    fn edit(finish: bool) -> u32 {
        reply(PAGE.with_borrow_mut(|page| {
            let page = page.as_mut().ok_or("no open page")?;
            let edit: Edit = read_request()?;
            let ink = edit.flat.ink()?;
            let active: Vec<_> = page.overrides().map(|(id, _)| id).collect();
            for id in active {
                page.remove(id);
            }
            for o in edit.overrides {
                page.apply(o);
            }
            let options = PageOptions {
                ruling: edit.ruling,
                ..Default::default()
            };
            let result = if finish {
                page.update(edit.revision, &ink, &edit.ids, options)
            } else {
                page.preview(edit.revision, &ink, &edit.ids, options)
            }
            .map_err(|e| e.to_string())?;
            serde_json::to_vec(&result).map_err(|e| e.to_string())
        }))
    }

    #[no_mangle]
    pub extern "C" fn page_preview() -> u32 {
        edit(false)
    }

    #[no_mangle]
    pub extern "C" fn page_update() -> u32 {
        edit(true)
    }
}

mod writer;

// Opt-in diagnostics (ADR 0029). The host calls debug_step once per stage
// and times each call: WebAssembly has no clock without imports. The plain
// recognize export never reaches this code.
thread_local! {
    static DEBUG: RefCell<Option<DebugRun<'static>>> = const { RefCell::new(None) };
}

#[no_mangle]
pub extern "C" fn debug_start() -> u32 {
    DEBUG.set(None);
    reply(engine().and_then(|engine| {
        let (input, options, beam, tta) = engine.request()?;
        if tta != Tta::Off {
            return Err("tta cannot be combined with debug".into());
        }
        let ink = input.ok_or("missing ink")?.ink()?;
        let run = engine
            .model
            .debug_run(ink, &options, beam)
            .map_err(|e| e.to_string())?;
        DEBUG.set(Some(run));
        Ok(Vec::new())
    }))
}

/// Run one stage and reply with its JSON name, or nothing when all are done.
#[no_mangle]
pub extern "C" fn debug_step() -> u32 {
    reply(DEBUG.with_borrow_mut(|slot| {
        let run = slot.as_mut().ok_or("no debug run")?;
        match run.step() {
            Ok(Some(stage)) => Ok(format!("\"{}\"", stage.name()).into_bytes()),
            Ok(None) => Ok(Vec::new()),
            Err(e) => {
                *slot = None;
                Err(e.to_string())
            }
        }
    }))
}

#[no_mangle]
pub extern "C" fn debug_finish() -> u32 {
    #[derive(serde::Serialize)]
    struct Reply<'a> {
        result: &'a Recognition,
        debug: &'a RecognitionDebug,
    }
    reply(
        DEBUG
            .take()
            .ok_or_else(|| "no debug run".to_string())
            .and_then(|run| {
                let (result, debug) = run.finish().map_err(|e| e.to_string())?;
                serde_json::to_vec(&Reply {
                    result: &result,
                    debug: &debug,
                })
                .map_err(|e| e.to_string())
            }),
    )
}
