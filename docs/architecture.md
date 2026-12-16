# Architecture

```
          pen input (InkML, editor strokes)
                       │
          crates/inkml ▼  read / write InkML
                     Ink { strokes: [Stroke { points: [Point { x, y, t, pressure }] }] }
                       │
  crates/recognizer    ▼  preprocess: resample, normalise size, slant, baseline, features
                       │
                       ▼  encoder network (pure Rust runtime, weights from safetensors)
                       │
                       ▼  CTC decoding: greedy, beam search, lexicon, n-gram LM
                       │
                     Recognition { candidates: [Candidate { text, score, spans }] }
                       │
                       ▼  stored next to the ink as an InkML annotation (profile M0.5)
```

## Languages and boundaries

| Concern | Language | Where | Why |
| --- | --- | --- | --- |
| Recognition time: preprocessing, inference, decoding | Rust | `crates/recognizer` | One engine for native and WebAssembly, no C/C++ runtime |
| Formats and tooling: InkML, scoring, manifests, fixtures | Rust | `crates/inkml`, `crates/eval`, `crates/fixtures` | Shared with the engine, testable in CI |
| Training, experiments, analysis | Julia | `ml/` | Mature differentiable programming (Lux.jl, Flux.jl), GPU via CUDA.jl, fast numerics |

There is no Python in this repository.

## Keeping training and inference identical

1. **Preprocessing lives only in Rust.** A small `cdylib` crate (task M2.1) exposes a C interface. Julia calls it with `ccall`, so the features a model is trained on are produced by the same code that runs in the browser.
2. **Weights are exported as safetensors** from Julia (task M3.1) and loaded by the Rust runtime. Parity tests compare Rust and Julia outputs on fixed inputs within a tolerance.
3. **Decoding lives in Rust** (task M2.3). Julia may use a simple greedy decoder for training-time metrics only.

## Constraints on `crates/recognizer`

- Builds for `wasm32-unknown-unknown`, checked in CI.
- No C or C++ dependencies, no threads, no file system, no network. The host passes bytes in.
- Results are versioned (`RESULT_VERSION`) and link characters to stroke ranges (`Span`, `InkRange`), so editors can highlight, correct and search ink.

## Integration

`inkcommons-core` owns editor-side reading and writing of results (task M4.1). The editors (`inkcommons-plugin`, `inkcommons-obsidian`) load the WebAssembly module lazily and never send ink off the device unless the user opts in to an external backend (task M4.3).
