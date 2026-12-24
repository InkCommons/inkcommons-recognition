# 0012 · Editable lines in the WebAssembly package

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17
- Task: [M3.3 and M3.4 follow-up · #41](https://github.com/InkCommons/inkcommons-recognition/issues/41)

## Context

The [batch ABI](0010-wasm-package.md) finishes each request in one call.
An editor needs to keep [incremental state](0011-incremental-recognition.md)
across calls, potentially for several lines sharing the same packed model.

## Decision

Keep the existing Rust-owned byte buffer. Pass one flat stroke per edit
and return opaque, instance-local u32 session IDs to the [wrapper](../../crates/wasm/README.md).
IDs increase monotonically and creation fails on exhaustion. No Rust
addresses cross the boundary as handles.

Store the immutable model and optional language resources once per instance.
Each session owns its options, ink and latest encoding. Previews remain
greedy. Finish uses the batch search settings and sidecars, reusing a
current encoding when available. Remove the handle before final decoding
so that even an error ends the request.

## Consequences

The host must finish or dispose every line. The JS wrapper makes disposal
idempotent for cleanup in a finally block. Wasm rejects stale IDs. Released
heap space is available to subsequent calls while linear memory retains its
high-water mark. The batch API and v1 recognition schema stay unchanged.
