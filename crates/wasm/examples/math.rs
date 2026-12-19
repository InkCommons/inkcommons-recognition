//! Optional maths module for JS hosts (M8.10). See ../README.md and js/math.mjs.
#[path = "../src/buffer.rs"]
mod buffer;
#[path = "../src/flat.rs"]
mod flat;
use buffer::{reply, BUFFER};
use flat::Flat;
use inkcommons_recognizer::math_parse::Rescoring;
use inkcommons_recognizer::math_prior::LatexPrior;
use inkcommons_recognizer::page::{
    recognize_math_page_rescored, recognize_math_region_rescored, PageOptions, Ruling,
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

/// Optional LaTeX prior (M8.11c) and its weight, loaded after the model.
struct Prior {
    prior: LatexPrior,
    weight: f32,
}

static PRIOR: OnceLock<Prior> = OnceLock::new();

/// Largest accepted prior weight. The M8.11c dev choice is 0.25.
const MAX_PRIOR_WEIGHT: f32 = 16.;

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
    /// Rescore with the loaded LaTeX prior (default true when one is loaded).
    prior: Option<bool>,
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

/// The buffer holds a LaTeX prior file (`inkcommons-latex-prior 1`, UTF-8).
/// Later readings rescore their candidates with it at `weight` (M8.11c).
#[no_mangle]
pub extern "C" fn load_math_prior(weight: f32) -> u32 {
    let bytes = BUFFER.take();
    reply((|| {
        if !(weight.is_finite() && weight > 0. && weight <= MAX_PRIOR_WEIGHT) {
            return Err(format!(
                "prior weight must be above 0 and at most {MAX_PRIOR_WEIGHT}"
            ));
        }
        let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
        let prior = LatexPrior::from_text(text)?;
        PRIOR
            .set(Prior { prior, weight })
            .map_err(|_| "prior already loaded")?;
        Ok(Vec::new())
    })())
}

fn rescoring(request: &Request) -> Option<Rescoring<'static>> {
    let Prior { prior, weight } = PRIOR.get()?;
    request.prior.unwrap_or(true).then_some(Rescoring {
        prior,
        weight: *weight,
    })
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
        let rescoring = rescoring(&request);
        let ink = request.flat.ink()?;
        let strokes: Vec<u32> = (0..ink.strokes.len() as u32).collect();
        let result = recognize_math_region_rescored(
            &engine.model,
            &ink,
            &strokes,
            &engine.id,
            n,
            rescoring.as_ref(),
        )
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
        let rescoring = rescoring(&request);
        let ink = request.flat.ink()?;
        let result = recognize_math_page_rescored(
            &engine.model,
            &ink,
            page,
            &engine.id,
            n,
            rescoring.as_ref(),
        )
        .map_err(|e| e.to_string())?;
        serde_json::to_vec(&result).map_err(|e| e.to_string())
    })())
}
