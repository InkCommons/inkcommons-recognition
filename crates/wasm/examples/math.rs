//! Optional maths module for JS hosts (M8.10). See ../README.md and js/math.mjs.
#[path = "../src/buffer.rs"]
mod buffer;
#[path = "../src/flat.rs"]
mod flat;
use buffer::{reply, BUFFER};
use flat::Flat;
use inkcommons_recognizer::page::{
    recognize_math_page, recognize_math_region, PageOptions, Ruling,
};
use inkcommons_recognizer::symbol_mlp::{StrokeModel, SymbolMlp};
use inkcommons_recognizer::Model;
use serde::Deserialize;
use std::sync::OnceLock;

/// Most candidates per region.
const MAX_CANDIDATES: usize = 16;

struct Engine {
    model: StrokeModel,
    id: Model,
}

static ENGINE: OnceLock<Engine> = OnceLock::new();

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Id {
    id: String,
    version: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    flat: Flat,
    max_candidates: Option<usize>,
    /// Page requests only.
    ruling: Option<Ruling>,
}

fn split<'a>(bytes: &'a [u8], len: usize, what: &str) -> Result<(&'a [u8], &'a [u8]), String> {
    bytes
        .split_at_checked(len)
        .ok_or_else(|| format!("invalid {what} length"))
}

/// The buffer holds the pair model, its alphabet, the context model, its
/// alphabet and the UTF-8 JSON model ID `{"id", "version"}`, in that order.
#[no_mangle]
pub extern "C" fn load_math(
    pairs: usize,
    pairs_alphabet: usize,
    context: usize,
    context_alphabet: usize,
) -> u32 {
    let bytes = BUFFER.take();
    reply((|| {
        let (pairs, rest) = split(&bytes, pairs, "pair model")?;
        let (pairs_alphabet, rest) = split(rest, pairs_alphabet, "pair alphabet")?;
        let (context, rest) = split(rest, context, "context model")?;
        let (context_alphabet, id) = split(rest, context_alphabet, "context alphabet")?;
        let Id { id, version } = serde_json::from_slice(id).map_err(|e| e.to_string())?;
        if id.is_empty() || version.is_empty() {
            return Err("expected a model ID and version".into());
        }
        let mlp = |w, a| SymbolMlp::from_bytes(w, a).map_err(|e| e.to_string());
        let model = StrokeModel::new(mlp(pairs, pairs_alphabet)?, mlp(context, context_alphabet)?)
            .map_err(|e| e.to_string())?;
        ENGINE
            .set(Engine {
                model,
                id: Model { id, version },
            })
            .map_err(|_| "model already loaded")?;
        Ok(Vec::new())
    })())
}

fn request() -> Result<(&'static Engine, Request, usize), String> {
    let engine = ENGINE.get().ok_or("no model loaded")?;
    let request: Request = serde_json::from_slice(&BUFFER.take()).map_err(|e| e.to_string())?;
    let n = request.max_candidates.unwrap_or(5);
    if !(1..=MAX_CANDIDATES).contains(&n) {
        return Err(format!(
            "maxCandidates must be between 1 and {MAX_CANDIDATES}"
        ));
    }
    Ok((engine, request, n))
}

/// Read every stroke of the request as one maths region. Returns a maths
/// result v1 in request stroke indices.
#[no_mangle]
pub extern "C" fn recognize() -> u32 {
    reply((|| {
        let (engine, request, n) = request()?;
        if request.ruling.is_some() {
            return Err("ruling applies to pages only".into());
        }
        let ink = request.flat.ink()?;
        let strokes: Vec<u32> = (0..ink.strokes.len() as u32).collect();
        let result = recognize_math_region(&engine.model, &ink, &strokes, &engine.id, n)
            .map_err(|e| e.to_string())?;
        serde_json::to_vec(&result).map_err(|e| e.to_string())
    })())
}

/// Analyse a page (M5.2) and read each maths region it finds.
#[no_mangle]
pub extern "C" fn recognize_page() -> u32 {
    reply((|| {
        let (engine, request, n) = request()?;
        let page = PageOptions {
            ruling: request.ruling,
            ..Default::default()
        };
        let ink = request.flat.ink()?;
        let result = recognize_math_page(&engine.model, &ink, page, &engine.id, n)
            .map_err(|e| e.to_string())?;
        serde_json::to_vec(&result).map_err(|e| e.to_string())
    })())
}
