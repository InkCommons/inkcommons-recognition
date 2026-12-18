//! Optional ICgs playback buffer and school example metadata for JS hosts.
#[path = "../src/buffer.rs"]
mod buffer;
use buffer::{reply, BUFFER};
use inkcommons_gesture::{
    replay::{replay, Placement, Reading},
    FrenchHand, Marks, Settings, WriterSettings,
};
use inkcommons_recognizer::{v2, Span};
use serde::Deserialize;
use std::cell::RefCell;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    hand: String,
    seed: String,
    #[serde(default)]
    placement: Placement,
    // Null or absent means the preset's defaults.
    marks: Option<Marks>,
    writer: Option<WriterSettings>,
    text: Option<String>,
    spans: Option<Vec<Span>>,
    result: Option<v2::Recognition>,
    candidate: Option<usize>,
    inkml: Option<String>,
}

// Same six doubles as Cursive examples/opentype/study.rs.
thread_local! {
    static POINTS: RefCell<Vec<[f64; 6]>> = const { RefCell::new(Vec::new()) };
}

#[no_mangle]
pub extern "C" fn points() -> *const f64 {
    POINTS.with_borrow(|p| p.as_ptr().cast())
}

#[no_mangle]
pub extern "C" fn point_count() -> usize {
    POINTS.with_borrow(Vec::len)
}

#[no_mangle]
pub extern "C" fn school_replay() -> u32 {
    POINTS.with_borrow_mut(Vec::clear);
    reply(run(&BUFFER.take()))
}

fn run(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let request: Request = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let hand = FrenchHand::from_name(&request.hand).ok_or("unknown hand preset")?;
    let seed = request.seed.parse().map_err(|_| "invalid seed")?;
    let source = request
        .inkml
        .as_deref()
        .map(inkcommons_inkml::read)
        .transpose()
        .map_err(|e| e.to_string())?;
    let reading = match (
        &request.text,
        &request.result,
        request.candidate,
        &request.spans,
    ) {
        (Some(text), None, None, None) => Reading::Text(text),
        (Some(text), None, None, Some(spans)) => Reading::Aligned(text, spans),
        (None, Some(result), Some(index), None) => Reading::V2(result, index),
        _ => return Err("supply text or a result with its confirmed candidate index".into()),
    };
    let demo = replay(
        reading,
        hand,
        seed,
        &Settings {
            marks: request.marks.unwrap_or_default(),
            writer: request.writer.unwrap_or_default(),
        },
        request.placement,
        source.as_ref().map(|d| &d.ink),
    )?;
    let metadata = serde_json::to_vec(&demo).map_err(|e| e.to_string())?;
    POINTS.with_borrow_mut(|out| {
        out.extend(demo.points.iter().map(|p| {
            [
                p.x,
                p.y,
                p.pressure,
                p.time_ms,
                p.pen_down.into(),
                p.letter.into(),
            ]
        }));
    });
    Ok(metadata)
}
