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
    recognize_math_page_rescored, recognize_math_region_rescored, recognize_math_system,
    PageOptions, Ruling,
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
    /// `recognize` only: a braced system of equations gives a maths system
    /// result (ADR 0050, proposed) instead of one formula.
    systems: Option<bool>,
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
        if request.systems.unwrap_or(false) {
            if let Some(system) =
                recognize_math_system(&engine.model, &ink, &engine.id, rescoring.as_ref())
            {
                return serde_json::to_vec(&system).map_err(|e| e.to_string());
            }
        }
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
        if request.systems.is_some() {
            return Err("systems applies to recognize only".into());
        }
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

/// Optional second-reader result. Never append to the ordinary reader's list.
#[cfg(feature = "quantified-suggestions")]
#[no_mangle]
pub extern "C" fn suggest_quantified() -> u32 {
    use inkcommons_recognizer::math_structure::sentence::suggest;
    reply((|| {
        let (engine, request, _) = request()?;
        if request.ruling.is_some()
            || request.max_candidates.is_some()
            || request.prior.is_some()
            || request.systems.is_some()
        {
            return Err("quantified suggestions use one whole region and fixed settings".into());
        }
        let ink = request.flat.ink()?;
        if engine.model.vocabulary() != inkcommons_math::Version::V2 {
            return Ok(br#"{"status":"unsupported"}"#.to_vec());
        }
        let result = match suggest(&engine.model, &ink, &engine.id)? {
            None => serde_json::json!({"status":"abstain"}),
            Some(s) => serde_json::json!({"status":"suggested","model":engine.id,
             "vocabulary":engine.model.vocabulary().name(),"order":if s.moved==0{"capture"}else{"prefix-last"},
             "movedStrokes":s.moved,"rank":s.rank,"candidate":s.candidate}),
        };
        serde_json::to_vec(&result).map_err(|e| e.to_string())
    })())
}

/// Return an existing candidate index without rewriting the ranked snapshot.
/// A partial or uncovered graph cannot receive a recommendation.
#[cfg(feature = "math-meaning")]
#[no_mangle]
pub extern "C" fn recommend_quantified() -> u32 {
    use inkcommons_recognizer::{
        math::MathRecognition, math_parse::candidate_graph, math_structure::quantified::pick,
    };
    reply((|| {
        let bytes = BUFFER.take();
        if bytes.len() > 1 << 20 {
            return Err("snapshot exceeds 1 MiB".into());
        }
        let r: MathRecognition = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if r.partial
            || r.candidates.is_empty()
            || r.candidates.len() > MAX_CANDIDATES
            || r.candidates
                .iter()
                .any(|c| !c.unassigned.is_empty() || c.symbols.len() > 128)
        {
            return Ok(b"null".to_vec());
        }
        // Check the same contiguous stroke coverage without allocating by
        // user-supplied stroke IDs. The host still owns the original ink.
        let mut coverage = None;
        for c in &r.candidates {
            let mut ranges: Vec<_> = c
                .symbols
                .iter()
                .flat_map(|s| s.ink.iter())
                .map(|s| (s.stroke, s.start, s.end))
                .collect();
            ranges.sort_unstable();
            let mut ends = Vec::new();
            for (stroke, start, end) in ranges {
                if stroke as usize == ends.len() {
                    ends.push(0);
                }
                if ends.get(stroke as usize) != Some(&start) {
                    return Ok(b"null".to_vec());
                }
                ends[stroke as usize] = end;
            }
            if coverage.as_ref().is_some_and(|previous| previous != &ends) {
                return Ok(b"null".to_vec());
            }
            coverage = Some(ends);
        }
        let graphs: Vec<_> = r.candidates.iter().map(candidate_graph).collect();
        let ranked: Vec<_> = graphs
            .iter()
            .zip(&r.candidates)
            .map(|(g, c)| (g, c.score))
            .collect();
        serde_json::to_vec(&pick(&ranked, true)).map_err(|e| e.to_string())
    })())
}

/// Optional scalar interpretation of one candidate. A separate response
/// keeps semantic guesses outside maths result v1 and the ink annotation.
#[cfg(feature = "math-meaning")]
#[no_mangle]
pub extern "C" fn interpret(index: usize, absolute_value: u32) -> u32 {
    interpret_in(index, absolute_value, None)
}

/// Interpret arrow variables within a caller-declared Euclidean space.
#[cfg(feature = "math-meaning")]
#[no_mangle]
pub extern "C" fn interpret_euclidean(index: usize, absolute_value: u32, dimension: u32) -> u32 {
    interpret_in(index, absolute_value, Some(dimension))
}

#[cfg(feature = "math-meaning")]
fn interpret_in(index: usize, absolute_value: u32, dimension: Option<u32>) -> u32 {
    use inkcommons_math::meaning::{export, export_euclidean, Abstain, Bars, Euclidean};
    use inkcommons_recognizer::{math::MathRecognition, math_parse::candidate_graph};
    use serde_json::json;
    reply((|| {
        let bytes = BUFFER.take();
        if bytes.len() > 1 << 20 {
            return Err("snapshot exceeds 1 MiB".into());
        }
        let space = match dimension {
            None => None,
            Some(2) => Some(Euclidean::Plane),
            Some(3) => Some(Euclidean::Space),
            _ => return Err("expected Euclidean dimension 2 or 3".into()),
        };
        let bars = match absolute_value {
            0 => Bars::Unspecified,
            1 => Bars::AbsoluteValue,
            _ => return Err("invalid absolute value setting".into()),
        };
        // Deserialization validates graph edges, vocabulary and both projections.
        let result: MathRecognition = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let abstain = |reason: &str| json!({"status":"abstain","reason":reason});
        let response = if result.partial {
            abstain("partial")
        } else {
            let c = result
                .candidates
                .get(index)
                .ok_or("candidate out of range")?;
            if !c.unassigned.is_empty() {
                abstain("unassigned")
            } else {
                let graph = candidate_graph(c);
                let interpretation = match space {
                    Some(space) => export_euclidean(&graph, bars, space),
                    None => export(&graph, bars),
                };
                match interpretation {
                    Ok(m) => json!({
                        "status":"interpreted",
                        "mathJSON":serde_json::from_str::<serde_json::Value>(&m.math_json).map_err(|e|e.to_string())?,
                        "contentMathML":m.content_mathml
                    }),
                    Err(Abstain::Unsupported) => abstain("unsupported"),
                    Err(Abstain::Ambiguous) => abstain("ambiguous"),
                    Err(Abstain::InvalidGraph) => abstain("invalid-graph"),
                    Err(Abstain::Limit) => abstain("limit"),
                }
            }
        };
        serde_json::to_vec(&response).map_err(|e| e.to_string())
    })())
}

/// Lab-only comparison. Preserve the ordinary Formula response as a nested
/// result so the host can check every stroke link independently.
#[cfg(feature = "view-probe")]
#[no_mangle]
pub extern "C" fn view_probe(mode: u32) -> u32 {
    use inkcommons_recognizer::page::view_probe::{run, Arm};
    reply((|| {
        let arm = match mode {
            0 => Arm::Capture,
            1 => Arm::Spatial,
            2 => Arm::Image,
            3 => Arm::Geometry,
            _ => return Err("unknown view probe arm".into()),
        };
        let (engine, req, n) = request()?;
        if req.ruling.is_some() {
            return Err("no page ruling in a view probe".into());
        }
        let prior = rescoring(&req);
        let ink = req.flat.ink()?;
        let reading = run(arm, &engine.model, &ink, &engine.id, n, prior.as_ref())?;
        serde_json::to_vec(&(reading.passes, reading.proposed, reading.result))
            .map_err(|e| e.to_string())
    })())
}
