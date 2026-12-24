# 0045 · C interface for native hosts

- Status: proposed
- Date: 2026-12-24
- Task: [#356](https://github.com/InkCommons/inkcommons-recognition/issues/356)

## Context

The recogniser runs in browsers through the WebAssembly wrapper
(`crates/wasm`, [ADR 0010](0010-wasm-package.md)). Native hosts have no
equivalent: `crates/preprocess-ffi` only exposes preprocessing for training
in Julia. The public Julia package InkCommons.jl needs line, word and maths
recognition with the published models, and must give the same readings as
the Rust code, so it cannot reimplement inference.

## Decision

- Add `crates/capi` (package `inkcommons-capi`, library `inkcommons`), a
  native-only cdylib. It depends on `crates/recognizer` with the `serde`
  feature and on `crates/inkml`, and adds nothing to them: the recogniser
  stays free of file system access and keeps building for
  `wasm32-unknown-unknown`. The crate reads the model files the host names.
- The C interface (`crates/capi/inkcommons.h`) moves bytes only. Every
  request and reply is UTF-8 JSON with a `version` field, 1 for now.
  Requests are borrowed for one call; replies are owned by the library and
  released with `inkcommons_reply_free`, on success and on error. Engines
  are released with `inkcommons_engine_free`. `inkcommons_abi_version`
  returns 1; a change of functions or ownership rules bumps it.
- Functions: load an engine from model files; read one line or word
  (recognition result v1); read every stroke as one formula (maths result
  v1); analyse a page without a model. Results keep the contracts of
  `docs/spec/`, so stroke links index the request's strokes.
- Settings and defaults are those of the WebAssembly wrapper: the same
  request fields (`maxCandidates`, `markOrder`, `outputType`, beam and LM
  options), and the LM chosen by the request's language.
- The default build enables no experimental recogniser feature. Its
  readings equal `inkrec recognize` and the new `inkrec math-read`, built
  the same way; host parity tests compare with them.
- The workflow `.github/workflows/capi.yml` builds the library for linux
  x86_64 and aarch64, macOS x86_64 and aarch64 and windows x86_64 and
  uploads each as a workflow artifact (`inkcommons-capi-<target>.tar.gz`
  with its SHA-256). Its release job attaches them to a GitHub release for
  a tag `capi-v*` only when the repository variable `CAPI_RELEASE` is
  `enabled`. No release is published until the maintainer decides.

## Consequences

- Native hosts read ink locally with the same code as the browser. The ink
  never leaves the host; model files are fetched by the host, not by the
  library.
- The C interface is a new shared contract: a change goes through an ADR,
  bumps the request or ABI version and updates the InkCommons.jl binding.
- Linux builds target the glibc of Ubuntu 22.04 or later.
