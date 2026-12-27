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
    direction: String,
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
    direction: Text,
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
        direction: annotations
            .direction
            .map(|d| d.as_str().into())
            .unwrap_or_default(),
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
        direction: (&sample.direction).into(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::{null, null_mut};

    #[test]
    fn read_all_strokes_and_clear_on_error() {
        let xml = include_str!("../../../eval/fixtures/connected-ete.inkml");
        let (doc, _) = profile::read(xml).unwrap();
        let unlabelled = profile::update(xml, |p| {
            p.truth = None;
            p.truth_spans.clear();
        })
        .unwrap();
        let mut out = Output::default();
        // SAFETY: all non-null inputs remain valid and output is read only until free.
        unsafe {
            assert_eq!(inkcommons_read_inkml(null(), 0, null_mut()), INVALID_INPUT);
            assert_eq!(inkcommons_read_inkml(null(), 1, &mut out), INVALID_INPUT);
            assert_eq!(inkcommons_read_inkml(xml.as_ptr(), xml.len(), &mut out), OK);
            let xy = std::slice::from_raw_parts(out.xy, out.point_count);
            let offsets = std::slice::from_raw_parts(out.offsets, out.offset_count);
            assert_eq!(offsets.len(), doc.ink.strokes.len() + 1);
            assert_eq!(xy.len(), doc.ink.point_count());
            for (s, pair) in doc.ink.strokes.iter().zip(offsets.windows(2)) {
                let points = &xy[pair[0] as usize..pair[1] as usize];
                assert!(points
                    .iter()
                    .copied()
                    .eq(s.points.iter().map(|p| [p.x, p.y])));
            }
            assert_eq!(
                std::slice::from_raw_parts(out.truth.bytes, out.truth.len),
                "été".as_bytes()
            );
            assert_eq!(out.direction.len, 0);
            inkcommons_sample_free(out.owner);
            for (bytes, code) in [
                (unlabelled.as_bytes(), MISSING_TRUTH),
                (&[0xff][..], INVALID_PROFILE),
                (b"<ink/>", INVALID_PROFILE),
            ] {
                assert_eq!(
                    inkcommons_read_inkml(bytes.as_ptr(), bytes.len(), &mut out),
                    code
                );
                assert!(out.xy.is_null() && out.offsets.is_null() && out.truth.bytes.is_null());
                assert!(out.owner.is_null());
                inkcommons_sample_free(out.owner);
            }
        }
    }

    #[test]
    fn read_the_direction_token() {
        let xml = include_str!("../../../eval/fixtures/connected-ete.inkml");
        let xml =
            profile::update(xml, |p| p.direction = Some(profile::Direction::VerticalRl)).unwrap();
        let mut out = Output::default();
        // SAFETY: the input stays valid and output is read only until free.
        unsafe {
            assert_eq!(inkcommons_read_inkml(xml.as_ptr(), xml.len(), &mut out), OK);
            assert_eq!(
                std::slice::from_raw_parts(out.direction.bytes, out.direction.len),
                b"vertical-rl"
            );
            inkcommons_sample_free(out.owner);
            let bad = xml.replace(">vertical-rl<", ">vertical<");
            assert_eq!(
                inkcommons_read_inkml(bad.as_ptr(), bad.len(), &mut out),
                INVALID_PROFILE
            );
            assert!(out.direction.bytes.is_null() && out.owner.is_null());
        }
    }
}
