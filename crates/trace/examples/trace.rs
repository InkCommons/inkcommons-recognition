//! Private standalone Wasm size probe. The buffer takes RGB8 and returns UTF-8.
#[path = "../../wasm/src/buffer.rs"]
mod buffer;
use buffer::{reply, BUFFER};

#[no_mangle]
pub extern "C" fn trace_line(width: usize, height: usize) -> u32 {
    reply(
        inkcommons_trace::trace(&BUFFER.take(), width, height)
            .map(|xml| xml.into_bytes())
            .map_err(String::from),
    )
}
