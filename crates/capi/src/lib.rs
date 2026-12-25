//! C interface to InkCommons recognition for native hosts such as Julia.
//! See ../inkcommons.h for the functions and ../README.md for the JSON.
//!
//! The boundary only moves bytes: every request is UTF-8 JSON borrowed for
//! one call, every reply is UTF-8 JSON owned by this library until
//! [`inkcommons_reply_free`]. Panics never cross it.

mod engine;
mod gesture;
mod graphometry;
mod ink;
mod synthesis;

pub use engine::{Engine, MAX_MATH_CANDIDATES, REQUEST_VERSION};
pub use synthesis::{lines, ENGINE_MAX, LINE_PAUSE_MS, LINE_SPACING, LINE_WIDTH, PROFILE_HAND};

/// The reply of [`inkcommons_synthesize`] for a JSON request, without the C
/// boundary: the native reference of host parity tests.
pub fn synthesize_json(request: &[u8]) -> Result<Vec<u8>, String> {
    engine::parse(request)
        .and_then(synthesis::synthesize)
        .map_err(|f| f.message())
}
/// The reply of [`inkcommons_compare_gesture`] for a JSON request, without
/// the C boundary.
pub fn compare_gesture_json(engine: Option<&Engine>, request: &[u8]) -> Result<Vec<u8>, String> {
    engine::parse(request)
        .and_then(|r| gesture::compare_gesture(engine, r))
        .map_err(|f| f.message())
}
/// The reply of [`inkcommons_style_profile`] for a JSON request, without
/// the C boundary.
pub fn style_profile_json(engine: Option<&Engine>, request: &[u8]) -> Result<Vec<u8>, String> {
    engine::parse(request)
        .and_then(|r| graphometry::build(engine, r))
        .map_err(|f| f.message())
}

/// The reply of [`inkcommons_style_population`] for a JSON request, without
/// the C boundary.
pub fn style_population_json(request: &[u8]) -> Result<Vec<u8>, String> {
    engine::parse(request)
        .and_then(graphometry::pool)
        .map_err(|f| f.message())
}
use engine::{Failure, LoadRequest, MathRequest, PageRequest, TextRequest};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::null_mut;
use std::slice;

/// Version of the C functions and their ownership rules.
pub const ABI_VERSION: u32 = 1;

pub const OK: i32 = 0;
pub const INVALID_ARGUMENT: i32 = 1;
pub const INVALID_REQUEST: i32 = 2;
pub const UNSUPPORTED_VERSION: i32 = 3;
pub const FAILED: i32 = 4;
pub const PANIC: i32 = 5;

/// Opaque engine handle of the C interface.
pub struct InkcommonsEngine(Engine);

// Recognition calls share an engine across threads.
const _: () = {
    const fn shared<T: Send + Sync>() {}
    shared::<InkcommonsEngine>();
};

fn status(failure: &Failure) -> i32 {
    match failure {
        Failure::Request(_) => INVALID_REQUEST,
        Failure::Version(_) => UNSUPPORTED_VERSION,
        Failure::Failed(_) => FAILED,
    }
}

fn error_reply(message: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({ "error": message }))
        .unwrap_or_else(|_| br#"{"error":"unknown error"}"#.to_vec())
}

/// Hand `bytes` to the caller. Release with [`inkcommons_reply_free`].
///
/// # Safety
/// Both pointers are non-null and writable.
unsafe fn give(bytes: Vec<u8>, reply: *mut *mut u8, reply_len: *mut usize) {
    let boxed = bytes.into_boxed_slice();
    let len = boxed.len();
    let ptr = Box::into_raw(boxed).cast::<u8>();
    // SAFETY: the caller checked both pointers.
    unsafe {
        *reply = ptr;
        *reply_len = len;
    }
}

/// Borrow the request, run `f` without letting a panic escape, and write
/// the reply. Returns the status.
///
/// # Safety
/// `request` points to `request_len` readable bytes, unless it is null.
/// `reply` and `reply_len` are null or writable.
unsafe fn call(
    request: *const u8,
    request_len: usize,
    reply: *mut *mut u8,
    reply_len: *mut usize,
    f: impl FnOnce(&[u8]) -> Result<Vec<u8>, Failure>,
) -> i32 {
    if reply.is_null() || reply_len.is_null() {
        return INVALID_ARGUMENT;
    }
    let (code, bytes) = if request.is_null() || request_len > isize::MAX as usize {
        (INVALID_ARGUMENT, error_reply("null or oversized request"))
    } else {
        // SAFETY: non-null, and the caller guarantees the length.
        let bytes = unsafe { slice::from_raw_parts(request, request_len) };
        if std::str::from_utf8(bytes).is_err() {
            (INVALID_ARGUMENT, error_reply("request is not UTF-8"))
        } else {
            match catch_unwind(AssertUnwindSafe(|| f(bytes))) {
                Ok(Ok(out)) => (OK, out),
                Ok(Err(failure)) => (status(&failure), error_reply(&failure.message())),
                Err(_) => (PANIC, error_reply("internal error (panic)")),
            }
        }
    };
    // SAFETY: both checked above.
    unsafe { give(bytes, reply, reply_len) };
    code
}

#[no_mangle]
pub extern "C" fn inkcommons_abi_version() -> u32 {
    ABI_VERSION
}

/// # Safety
/// See inkcommons.h.
#[no_mangle]
pub unsafe extern "C" fn inkcommons_engine_load(
    request: *const u8,
    request_len: usize,
    engine: *mut *mut InkcommonsEngine,
    reply: *mut *mut u8,
    reply_len: *mut usize,
) -> i32 {
    if engine.is_null() {
        return INVALID_ARGUMENT;
    }
    // SAFETY: checked above.
    unsafe { *engine = null_mut() };
    // SAFETY: forwarded caller guarantees.
    unsafe {
        call(request, request_len, reply, reply_len, |bytes| {
            let loaded = Engine::load(engine::parse::<LoadRequest>(bytes)?)?;
            let summary = serde_json::to_vec(&loaded.summary())
                .map_err(|e| Failure::Failed(e.to_string()))?;
            *engine = Box::into_raw(Box::new(InkcommonsEngine(loaded)));
            Ok(summary)
        })
    }
}

/// # Safety
/// `engine` is null or a live engine; `request` as in [`call`].
unsafe fn with_engine(
    engine: *const InkcommonsEngine,
    request: *const u8,
    request_len: usize,
    reply: *mut *mut u8,
    reply_len: *mut usize,
    f: impl FnOnce(&Engine, &[u8]) -> Result<Vec<u8>, Failure>,
) -> i32 {
    // SAFETY: forwarded caller guarantees.
    unsafe {
        call(request, request_len, reply, reply_len, |bytes| {
            // SAFETY: null or live, per the caller.
            let engine = engine
                .as_ref()
                .ok_or_else(|| Failure::Request("no engine".into()))?;
            f(&engine.0, bytes)
        })
    }
}

/// # Safety
/// See inkcommons.h.
#[no_mangle]
pub unsafe extern "C" fn inkcommons_recognize_text(
    engine: *const InkcommonsEngine,
    request: *const u8,
    request_len: usize,
    reply: *mut *mut u8,
    reply_len: *mut usize,
) -> i32 {
    // SAFETY: forwarded caller guarantees.
    unsafe {
        with_engine(
            engine,
            request,
            request_len,
            reply,
            reply_len,
            |e, bytes| e.recognize_text(engine::parse::<TextRequest>(bytes)?),
        )
    }
}

/// # Safety
/// See inkcommons.h.
#[no_mangle]
pub unsafe extern "C" fn inkcommons_recognize_math(
    engine: *const InkcommonsEngine,
    request: *const u8,
    request_len: usize,
    reply: *mut *mut u8,
    reply_len: *mut usize,
) -> i32 {
    // SAFETY: forwarded caller guarantees.
    unsafe {
        with_engine(
            engine,
            request,
            request_len,
            reply,
            reply_len,
            |e, bytes| e.recognize_math(engine::parse::<MathRequest>(bytes)?),
        )
    }
}

/// # Safety
/// See inkcommons.h. `engine` is not used and may be null.
#[no_mangle]
pub unsafe extern "C" fn inkcommons_analyze_page(
    _engine: *const InkcommonsEngine,
    request: *const u8,
    request_len: usize,
    reply: *mut *mut u8,
    reply_len: *mut usize,
) -> i32 {
    // SAFETY: forwarded caller guarantees.
    unsafe {
        call(request, request_len, reply, reply_len, |bytes| {
            engine::analyze(engine::parse::<PageRequest>(bytes)?)
        })
    }
}

/// # Safety
/// See inkcommons.h. `engine` is null or a live engine; it is needed only
/// for text alignment (a request without `spans`).
#[no_mangle]
pub unsafe extern "C" fn inkcommons_compare_gesture(
    engine: *const InkcommonsEngine,
    request: *const u8,
    request_len: usize,
    reply: *mut *mut u8,
    reply_len: *mut usize,
) -> i32 {
    // SAFETY: null or a live engine from inkcommons_engine_load.
    let engine = unsafe { engine.as_ref() }.map(|e| &e.0);
    // SAFETY: forwarded caller guarantees.
    unsafe {
        call(request, request_len, reply, reply_len, |bytes| {
            gesture::compare_gesture(engine, engine::parse(bytes)?)
        })
    }
}

/// # Safety
/// See inkcommons.h. `engine` is null or a live engine; a profile needs its
/// text model.
#[no_mangle]
pub unsafe extern "C" fn inkcommons_style_profile(
    engine: *const InkcommonsEngine,
    request: *const u8,
    request_len: usize,
    reply: *mut *mut u8,
    reply_len: *mut usize,
) -> i32 {
    // SAFETY: null or a live engine from inkcommons_engine_load.
    let engine = unsafe { engine.as_ref() }.map(|e| &e.0);
    // SAFETY: forwarded caller guarantees.
    unsafe {
        call(request, request_len, reply, reply_len, |bytes| {
            graphometry::build(engine, engine::parse(bytes)?)
        })
    }
}

/// # Safety
/// See inkcommons.h. `engine` is not used and may be null.
#[no_mangle]
pub unsafe extern "C" fn inkcommons_style_population(
    _engine: *const InkcommonsEngine,
    request: *const u8,
    request_len: usize,
    reply: *mut *mut u8,
    reply_len: *mut usize,
) -> i32 {
    // SAFETY: forwarded caller guarantees.
    unsafe {
        call(request, request_len, reply, reply_len, |bytes| {
            graphometry::pool(engine::parse(bytes)?)
        })
    }
}

/// # Safety
/// See inkcommons.h. `engine` is not used and may be null.
#[no_mangle]
pub unsafe extern "C" fn inkcommons_synthesize(
    _engine: *const InkcommonsEngine,
    request: *const u8,
    request_len: usize,
    reply: *mut *mut u8,
    reply_len: *mut usize,
) -> i32 {
    // SAFETY: forwarded caller guarantees.
    unsafe {
        call(request, request_len, reply, reply_len, |bytes| {
            synthesis::synthesize(engine::parse(bytes)?)
        })
    }
}

/// # Safety
/// See inkcommons.h.
#[no_mangle]
pub unsafe extern "C" fn inkcommons_engine_free(engine: *mut InkcommonsEngine) {
    if !engine.is_null() {
        // SAFETY: created by Box::into_raw in inkcommons_engine_load.
        drop(unsafe { Box::from_raw(engine) });
    }
}

/// # Safety
/// See inkcommons.h.
#[no_mangle]
pub unsafe extern "C" fn inkcommons_reply_free(reply: *mut u8, reply_len: usize) {
    if !reply.is_null() {
        // SAFETY: created by `give` from a boxed slice of this length.
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(reply, reply_len)) });
    }
}
