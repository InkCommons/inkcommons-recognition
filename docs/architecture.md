# Architecture

```
          pen input (InkML, editor strokes)
                       │
          crates/inkml ▼  read / write InkML
                     Ink { strokes: [Stroke { points: [Point { x, y, t, pressure }] }] }
                       │
  crates/recognizer    ▼  preprocess: correct, normalise, resample, extract features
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

1. **Preprocessing lives only in Rust.** The `inkcommons-preprocess-ffi` crate exposes a C interface. Julia calls it with `ccall`, so the features a model is trained on are produced by the same code that runs in the browser.
2. **Weights are exported as safetensors** from Julia (task M3.1) and loaded by the Rust runtime. Parity tests compare Rust and Julia outputs on fixed inputs within a tolerance.
3. **Decoding lives in Rust** (task M2.3). Julia may use a simple greedy decoder for training-time metrics only.

## Line preprocessing

Rust callers use `inkcommons_recognizer::preprocess::preprocess(&ink, config)`.
The result contains `rows` and a matching `index_map`. See [ADR 0007](adr/0007-line-features-v1.md)
for geometry, defaults and alignment rules.

Build the native library from the repository root before using Julia.

```sh
cargo build -p inkcommons-preprocess-ffi --release
julia --project=ml -e 'using Pkg; Pkg.test()'
```

To override the platform default in `target/release`, set
`INKCOMMONS_PREPROCESS_LIB` to the full library path before the first call.
Standalone tests report a skip when the library is missing. CI and
`scripts/check.sh` build it and require the tests to run.

```julia
using InkCommonsML
xy = Float32[1 1 4; 1 3 2]  # one point per column
line = preprocess(xy, [0, 2, 3]; config = FeatureConfig(step = 0.5))
line.features[:, end]   # Float32[1.5, -0.5, 1] at the second stroke
line.index_map[:, end]  # UInt32[1, 0] in the original ink
```

Offsets are zero-based point counts including the final count. Julia copies
the 3 × frames features and 2 × frames indices before freeing Rust storage.
The [C header](../crates/preprocess-ffi/preprocess.h) defines array layouts,
ownership and error codes.

## Constraints on `crates/recognizer`

- Builds for `wasm32-unknown-unknown`, checked in CI.
- No C or C++ dependencies, no threads, no file system, no network. The host passes bytes in.
- Results are versioned (`RESULT_VERSION`) and link characters to stroke ranges (`Span`, `InkRange`), so editors can highlight, correct and search ink.

## Integration

`inkcommons-core` owns editor-side reading and writing of results (task M4.1). The editors (`inkcommons-plugin`, `inkcommons-obsidian`) load the WebAssembly module lazily and never send ink off the device unless the user opts in to an external backend (task M4.3).
