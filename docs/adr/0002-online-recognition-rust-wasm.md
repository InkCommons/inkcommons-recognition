# 0002 · Online recognition, Rust engine for WebAssembly, Julia for machine learning

- Status: accepted
- Date: 2026-12-16

## Context

InkCommons captures pen trajectories, so online recognition (points over time) is possible and usually more accurate than recognising images. Recognition should run on the user's device, including in a browser. The project does not use Python.

## Decision

1. **Online recognition** on stroke sequences is the primary approach. Offline (image) recognition is out of scope for now.
2. **Rust for everything that runs at recognition time**: preprocessing, inference, decoding, plus InkML and evaluation tooling. `crates/recognizer` builds for `wasm32-unknown-unknown` and has no C or C++ runtime, threads, file system or network access. The inference runtime is chosen in M0.7 among pure Rust options (burn, candle, tract, or a hand-written network for small models).
3. **Julia for machine learning**: training, experiments and analysis in `ml/`, with Lux.jl or Flux.jl and CUDA.jl.
4. **One preprocessing implementation**: Rust, exposed to Julia through a C interface called with `ccall`.
5. **safetensors** is the weight exchange format between Julia and Rust, with parity tests.
6. **No Python**, in code, scripts or CI.

## Consequences

- Training and inference cannot drift on preprocessing.
- Julia needs a safetensors writer (SafeTensors.jl or a small writer in `ml/`) and a build of the Rust `cdylib`.
- Some published models and tools that depend on Python are used only as references, not as dependencies.
