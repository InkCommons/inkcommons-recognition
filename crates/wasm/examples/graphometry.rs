// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Local JSON/Wasm measurement adapter. It does not fetch or store ink.
#[path = "../src/buffer.rs"]
mod buffer;

use buffer::{reply, BUFFER};
use inkcommons_graphometry::{measure, measure_with_time, TimeUnit};
use serde::Deserialize;

const MAX_REQUEST: usize = 4 * 1024 * 1024;
const MAX_STROKES: usize = 4096;
const MAX_POINTS: usize = 50_000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    inkml: String,
    document_id: String,
    time_unit: Option<String>,
}

/// The JavaScript adapter uses this bounded allocator rather than raw reserve.
#[no_mangle]
pub extern "C" fn graphometry_reserve(len: usize) -> *mut u8 {
    if len > MAX_REQUEST {
        return std::ptr::null_mut();
    }
    buffer::reserve(len)
}

/// Consume a local request and return a JSON report or UTF-8 error in the buffer.
#[no_mangle]
pub extern "C" fn graphometry_measure() -> u32 {
    reply(run(&BUFFER.take()))
}

fn run(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.len() > MAX_REQUEST {
        return Err("request too large".into());
    }
    let request: Request =
        serde_json::from_slice(bytes).map_err(|_| "invalid JSON request".to_owned())?;
    if request.document_id.len() > 256 {
        return Err("document id too long".into());
    }
    let document = inkcommons_inkml::read(&request.inkml)
        .map_err(|_| "invalid or unsupported InkML".to_owned())?;
    if document.ink.strokes.len() > MAX_STROKES || document.ink.point_count() > MAX_POINTS {
        return Err("ink exceeds measurement limits".into());
    }
    let result = match request.time_unit.as_deref() {
        None => measure(&document.ink, &request.document_id, &document.trace_ids),
        Some("milliseconds") => measure_with_time(
            &document.ink,
            &request.document_id,
            &document.trace_ids,
            TimeUnit::Milliseconds,
        ),
        Some("seconds") => measure_with_time(
            &document.ink,
            &request.document_id,
            &document.trace_ids,
            TimeUnit::Seconds,
        ),
        Some(_) => return Err("unsupported time unit".into()),
    };
    let report = result.map_err(|e| format!("invalid input: {e:?}"))?;
    serde_json::to_vec(&report).map_err(|e| e.to_string())
}
