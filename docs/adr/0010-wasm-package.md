# 0010 · WebAssembly line recognition API

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17
- Task: [M3.3 · #36](https://github.com/InkCommons/inkcommons-recognition/issues/36)

## Context

Editors have ordered strokes and the demo can have an entire InkML line.
Both need the same local [Rust engine](0005-inference-runtime.md), optional
[language resources](0008-ctc-decoding.md) and validated
[v1 snapshots](0003-recognition-result-v1.md). The host owns the model
files, original ink, revision tracking and persistence.

## Decision

Ship an import-free Rust cdylib and a dependency-free ES module with
TypeScript declarations. The [wrapper](../../crates/wasm/README.md)
implements the [core interface](https://github.com/InkCommons/inkcommons-core/blob/main/src/recognition.ts)
structurally. Each instance packs one model and its optional resources once.
Use the runtime survey's Rust-owned buffer approach. Transfer model files as
raw bytes and each line as one UTF-8 JSON request. Rust returns v1 JSON or
a separate error. Reacquire memory views after calls that may grow memory.

This small ABI needs no generated bindings, matching CLI installation,
host callbacks, exposed Rust object handles or unsafe slice reconstruction.
wasm-bindgen would be useful for richer object lifetimes or callbacks.
JSON costs copies and parsing, but keeps array lengths, optional channels
and strings explicit. Revisit binary channels if copying becomes significant
for incremental updates.

## Consequences

- Keep preprocessing, decoding, language selection and InkML reading in
  Rust. No contract, profile, model format or editor dependency changes.
- Calls return promises for editor compatibility. Inference is synchronous
  on the calling thread. Use a worker for interactive applications.
- Compare the packaged module with native Rust in CI on seed-generated
  weights. Track end-to-end costs in the [budget report](../../eval/reports/m3.3-wasm-budget.md).
  Phone profiling and partial results remain separate work.
