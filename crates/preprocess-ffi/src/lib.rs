//! Native training interface. See preprocess.h for the layout and ownership rules.

mod inkml;

use inkcommons_recognizer::marks::{delayed_marks, MarkOrder};
use inkcommons_recognizer::preprocess::{preprocess, FeatureConfig, FeatureError, Features};
use inkcommons_recognizer::{Ink, Point, Stroke};
use std::ffi::c_void;
use std::panic::catch_unwind;
use std::ptr::{null, null_mut};
use std::slice;

const OK: i32 = 0;
const INVALID_INPUT: i32 = 1;
const UNSUPPORTED_VERSION: i32 = 2;
const INVALID_CONFIG: i32 = 3;
const NON_FINITE_POINT: i32 = 4;
const TOO_LARGE: i32 = 5;
const PANIC: i32 = 6;

#[repr(C)]
pub struct Output {
    pub rows: *const [f32; 3],
    pub index_map: *const [u32; 2],
    pub len: usize,
    pub owner: *mut c_void,
}

const EMPTY: Output = Output {
    rows: null(),
    index_map: null(),
    len: 0,
    owner: null_mut(),
};

/// # Safety
/// For a nonempty slice the caller must supply a live, initialised, readable
/// array of the given length, unmodified for the duration of the borrow.
unsafe fn input<'a, T>(ptr: *const T, len: usize) -> Result<&'a [T], i32> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() || !ptr.is_aligned() || len > isize::MAX as usize / size_of::<T>() {
        return Err(INVALID_INPUT);
    }
    // SAFETY: checked alignment and size, caller guarantees the allocation.
    Ok(unsafe { slice::from_raw_parts(ptr, len) })
}

fn ink(xy: &[[f32; 2]], offsets: &[u32]) -> Result<Ink, i32> {
    if offsets.first() != Some(&0)
        || offsets.last().copied() != Some(xy.len() as u32)
        || !offsets.is_sorted()
    {
        return Err(INVALID_INPUT);
    }
    let strokes = offsets
        .windows(2)
        .map(|range| Stroke {
            points: xy[range[0] as usize..range[1] as usize]
                .iter()
                .map(|&[x, y]| Point::new(x, y))
                .collect(),
        })
        .collect();
    Ok(Ink { strokes })
}

fn process(xy: &[[f32; 2]], offsets: &[u32], config: FeatureConfig) -> Result<Output, i32> {
    let features = preprocess(&ink(xy, offsets)?, config).map_err(|error| match error {
        FeatureError::UnsupportedVersion => UNSUPPORTED_VERSION,
        FeatureError::InvalidConfig => INVALID_CONFIG,
        FeatureError::NonFinitePoint => NON_FINITE_POINT,
        FeatureError::TooLarge => TOO_LARGE,
    })?;
    if features.rows.is_empty() {
        return Ok(EMPTY);
    }
    let features = Box::new(features);
    Ok(Output {
        rows: features.rows.as_ptr(),
        index_map: features.index_map.as_ptr(),
        len: features.rows.len(),
        owner: Box::into_raw(features).cast(),
    })
}

#[repr(C)]
pub struct Pieces {
    pub pieces: *const [u32; 3],
    pub len: usize,
    pub owner: *mut c_void,
}

const NO_PIECES: Pieces = Pieces {
    pieces: null(),
    len: 0,
    owner: null_mut(),
};

fn order(xy: &[[f32; 2]], offsets: &[u32], mode: u32) -> Result<Pieces, i32> {
    let mode = match mode {
        0 => MarkOrder::Off,
        1 => MarkOrder::Strokes,
        2 => MarkOrder::Split,
        _ => return Err(INVALID_CONFIG),
    };
    let pieces: Box<Vec<[u32; 3]>> = Box::new(
        delayed_marks(&ink(xy, offsets)?, mode)
            .pieces()
            .iter()
            .map(|p| [p.stroke, p.start, p.end])
            .collect(),
    );
    if pieces.is_empty() {
        return Ok(NO_PIECES);
    }
    Ok(Pieces {
        pieces: pieces.as_ptr(),
        len: pieces.len(),
        owner: Box::into_raw(pieces).cast(),
    })
}

/// Writing order with delayed marks moved (see `marks::delayed_marks`) as
/// `[stroke, start, end)` point ranges of the input. Mode 0 keeps the order,
/// 1 moves whole strokes and 2 also splits hosts. Release the owner with
/// [`inkcommons_mark_order_free`] after the last read.
///
/// # Safety
/// The same input rules as [`inkcommons_preprocess`]. `out` must point to
/// separate writable storage for one Pieces.
#[no_mangle]
pub unsafe extern "C" fn inkcommons_mark_order(
    xy: *const [f32; 2],
    point_count: usize,
    offsets: *const u32,
    offset_count: usize,
    mode: u32,
    out: *mut Pieces,
) -> i32 {
    if out.is_null() || !out.is_aligned() {
        return INVALID_INPUT;
    }
    let result = catch_unwind(|| {
        if point_count > u32::MAX as usize || offset_count.saturating_sub(1) > u32::MAX as usize {
            return Err(TOO_LARGE);
        }
        // SAFETY: the C caller keeps both input arrays live and immutable.
        let xy = unsafe { input(xy, point_count)? };
        let offsets = unsafe { input(offsets, offset_count)? };
        order(xy, offsets, mode)
    });
    let (status, output) = match result {
        Ok(Ok(output)) => (OK, output),
        Ok(Err(code)) => (code, NO_PIECES),
        Err(_) => (PANIC, NO_PIECES),
    };
    // SAFETY: the caller provided writable aligned storage, possibly uninitialised.
    unsafe { out.write(output) };
    status
}

/// # Safety
/// Pass null or the original owner from `inkcommons_mark_order` exactly once.
#[no_mangle]
pub unsafe extern "C" fn inkcommons_mark_order_free(owner: *mut c_void) {
    if !owner.is_null() {
        // SAFETY: this is the unique pointer returned by Box::into_raw above.
        unsafe { drop(Box::from_raw(owner.cast::<Vec<[u32; 3]>>())) };
    }
}

/// Produce a read-only pair of arrays. Release the owner with
/// [`inkcommons_preprocess_free`] after the last read.
///
/// # Safety
/// Non-null inputs must cover the given counts of initialised elements for
/// this call. `out` must point to separate writable storage for one Output.
#[no_mangle]
pub unsafe extern "C" fn inkcommons_preprocess(
    xy: *const [f32; 2],
    point_count: usize,
    offsets: *const u32,
    offset_count: usize,
    config: FeatureConfig,
    out: *mut Output,
) -> i32 {
    if out.is_null() || !out.is_aligned() {
        return INVALID_INPUT;
    }
    let result = catch_unwind(|| {
        if point_count > u32::MAX as usize || offset_count.saturating_sub(1) > u32::MAX as usize {
            return Err(TOO_LARGE);
        }
        // SAFETY: the C caller keeps both input arrays live and immutable.
        let xy = unsafe { input(xy, point_count)? };
        let offsets = unsafe { input(offsets, offset_count)? };
        process(xy, offsets, config)
    });
    let (status, output) = match result {
        Ok(Ok(output)) => (OK, output),
        Ok(Err(code)) => (code, EMPTY),
        Err(_) => (PANIC, EMPTY),
    };
    // SAFETY: the caller provided writable aligned storage, possibly uninitialised.
    unsafe { out.write(output) };
    status
}

/// # Safety
/// Pass null or the original owner returned by `inkcommons_preprocess` exactly
/// once. Both arrays become invalid immediately. Only plain numeric buffers
/// are dropped, with no user callbacks or panicking destructors.
#[no_mangle]
pub unsafe extern "C" fn inkcommons_preprocess_free(owner: *mut c_void) {
    if !owner.is_null() {
        // SAFETY: this is the unique pointer returned by Box::into_raw above.
        unsafe { drop(Box::from_raw(owner.cast::<Features>())) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_order_returns_pieces_until_free() {
        // Two bodies, then a late accent over the first one.
        let xy = [
            [0., 1.],
            [0.5, 0.],
            [1., 1.],
            [2., 1.],
            [2.5, 0.],
            [3., 1.],
            [0.6, -0.5],
            [0.4, -0.2],
        ];
        let offsets = [0, 3, 6, 8];
        let mut out = NO_PIECES;
        // SAFETY: inputs live through the calls, output is read only before free.
        unsafe {
            assert_eq!(
                inkcommons_mark_order(xy.as_ptr(), 8, offsets.as_ptr(), 4, 1, &mut out),
                OK
            );
            let pieces = slice::from_raw_parts(out.pieces, out.len);
            assert_eq!(pieces, [[0, 0, 3], [2, 0, 2], [1, 0, 3]]);
            inkcommons_mark_order_free(out.owner);
            assert_eq!(
                inkcommons_mark_order(xy.as_ptr(), 8, offsets.as_ptr(), 4, 0, &mut out),
                OK
            );
            let pieces = slice::from_raw_parts(out.pieces, out.len);
            assert_eq!(pieces, [[0, 0, 3], [1, 0, 3], [2, 0, 2]]);
            inkcommons_mark_order_free(out.owner);
            assert_eq!(
                inkcommons_mark_order(xy.as_ptr(), 8, offsets.as_ptr(), 4, 9, &mut out),
                INVALID_CONFIG
            );
            assert!(out.pieces.is_null() && out.owner.is_null());
            assert_eq!(
                inkcommons_mark_order(null(), 0, [0].as_ptr(), 1, 1, &mut out),
                OK
            );
            assert_eq!(out.len, 0);
        }
    }

    #[test]
    fn null_buffers_and_empty_line() {
        let config = FeatureConfig::default();
        let mut out = EMPTY;
        let offsets = [0];
        // SAFETY: all non-null pointers address live arrays or writable output.
        unsafe {
            assert_eq!(
                inkcommons_preprocess(null(), 0, offsets.as_ptr(), 1, config, null_mut()),
                INVALID_INPUT
            );
            assert_eq!(
                inkcommons_preprocess(null(), 1, offsets.as_ptr(), 1, config, &mut out),
                INVALID_INPUT
            );
            assert_eq!(
                inkcommons_preprocess(null(), 0, null(), 1, config, &mut out),
                INVALID_INPUT
            );
            assert_eq!(
                inkcommons_preprocess(null(), 0, offsets.as_ptr(), 1, config, &mut out),
                OK
            );
            assert_eq!(out.len, 0);
            assert!(out.rows.is_null() && out.index_map.is_null() && out.owner.is_null());
            inkcommons_preprocess_free(out.owner);
        }
    }

    #[test]
    fn output_lives_until_free_and_errors_clear_it() {
        let config = FeatureConfig::default();
        let mut out = EMPTY;
        let offsets = [0, 1];
        // SAFETY: inputs live through the call, output is read only before free.
        unsafe {
            assert_eq!(
                inkcommons_preprocess(
                    [[2., 3.]].as_ptr(),
                    1,
                    offsets.as_ptr(),
                    2,
                    config,
                    &mut out
                ),
                OK
            );
            assert_eq!(out.len, 1);
            assert_eq!(*out.rows, [0., 0., 1.]);
            assert_eq!(*out.index_map, [0, 0]);
            inkcommons_preprocess_free(out.owner);

            assert_eq!(
                inkcommons_preprocess(null(), 0, offsets.as_ptr(), 2, config, &mut out),
                INVALID_INPUT
            );
            assert_eq!(out.len, 0);
            assert!(out.rows.is_null() && out.index_map.is_null() && out.owner.is_null());
        }
    }
}
