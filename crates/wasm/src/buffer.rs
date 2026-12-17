use std::cell::RefCell;

// The host only writes into a Rust-owned buffer. No host pointers or
// capacities cross back into Rust. Consuming the input releases model bytes.
thread_local! {
    pub(crate) static BUFFER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[no_mangle]
pub extern "C" fn reserve(len: usize) -> *mut u8 {
    BUFFER.with_borrow_mut(|b| {
        b.clear();
        if b.try_reserve_exact(len).is_err() {
            return std::ptr::null_mut();
        }
        b.resize(len, 0);
        b.as_mut_ptr()
    })
}

pub(crate) fn reply(result: Result<Vec<u8>, String>) -> u32 {
    let (status, bytes) = match result {
        Ok(bytes) => (0, bytes),
        Err(message) => (1, message.into_bytes()),
    };
    BUFFER.set(bytes);
    status
}

#[no_mangle]
pub extern "C" fn output_ptr() -> *const u8 {
    BUFFER.with_borrow(|b| b.as_ptr())
}

#[no_mangle]
pub extern "C" fn output_len() -> usize {
    BUFFER.with_borrow(|b| b.len())
}
