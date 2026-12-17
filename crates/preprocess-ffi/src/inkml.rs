use super::{input, INVALID_INPUT, OK, PANIC, TOO_LARGE};
use inkcommons_inkml::profile;
use std::ffi::c_void;
use std::panic::catch_unwind;

const INVALID_PROFILE: i32 = 7;
const MISSING_TRUTH: i32 = 8;

struct Sample {
    xy: Vec<[f32; 2]>,
    offsets: Vec<u32>,
    truth: String,
    hand: String,
    language: String,
}

#[derive(Default)]
#[repr(C)]
pub struct Text {
    bytes: *const u8,
    len: usize,
}

impl From<&String> for Text {
    fn from(s: &String) -> Self {
        Self {
            bytes: s.as_ptr(),
            len: s.len(),
        }
    }
}

#[derive(Default)]
#[repr(C)]
pub struct Output {
    xy: *const [f32; 2],
    point_count: usize,
    offsets: *const u32,
    offset_count: usize,
    truth: Text,
    hand: Text,
    language: Text,
    owner: *mut c_void,
}

fn parse(bytes: &[u8]) -> Result<Output, i32> {
    let xml = std::str::from_utf8(bytes).map_err(|_| INVALID_PROFILE)?;
    let (doc, annotations) = profile::read(xml).map_err(|_| INVALID_PROFILE)?;
    let mut sample = Box::new(Sample {
        xy: Vec::with_capacity(doc.ink.point_count()),
        offsets: vec![0],
        truth: annotations.truth.ok_or(MISSING_TRUTH)?,
        hand: annotations.hand.unwrap_or_default(),
        language: annotations.language.unwrap_or_default(),
    });
    for stroke in doc.ink.strokes {
        sample.xy.extend(stroke.points.iter().map(|p| [p.x, p.y]));
        sample
            .offsets
            .push(u32::try_from(sample.xy.len()).map_err(|_| TOO_LARGE)?);
    }
    Ok(Output {
        xy: sample.xy.as_ptr(),
        point_count: sample.xy.len(),
        offsets: sample.offsets.as_ptr(),
        offset_count: sample.offsets.len(),
        truth: (&sample.truth).into(),
        hand: (&sample.hand).into(),
        language: (&sample.language).into(),
        owner: Box::into_raw(sample).cast(),
    })
}

/// # Safety
/// Keep the input bytes live and immutable during the call. Supply separate
/// writable storage for one Output. See preprocess.h for ownership.
#[no_mangle]
pub unsafe extern "C" fn inkcommons_read_inkml(
    xml: *const u8,
    len: usize,
    out: *mut Output,
) -> i32 {
    if out.is_null() || !out.is_aligned() {
        return INVALID_INPUT;
    }
    // SAFETY: the caller guarantees the input allocation.
    let result = catch_unwind(|| parse(unsafe { input(xml, len)? })).unwrap_or(Err(PANIC));
    let status = result.as_ref().err().copied().unwrap_or(OK);
    // SAFETY: the caller provides separate writable storage.
    unsafe { out.write(result.unwrap_or_default()) };
    status
}

/// # Safety
/// Pass null or one owner from inkcommons_read_inkml exactly once, after
/// the last read of any returned buffer.
#[no_mangle]
pub unsafe extern "C" fn inkcommons_sample_free(owner: *mut c_void) {
    if !owner.is_null() {
        // SAFETY: the caller supplies the original, uniquely owned allocation.
        unsafe { drop(Box::from_raw(owner.cast::<Sample>())) };
    }
}
