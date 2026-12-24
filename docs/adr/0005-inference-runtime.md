# 0005 · Hand-written Rust inference for the BiLSTM baseline

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17
- Task: [M0.7 · #11](https://github.com/InkCommons/inkcommons-recognition/issues/11)

## Context

[ADR 0002](0002-online-recognition-rust-wasm.md) puts inference in Rust on
native and `wasm32-unknown-unknown`. The host supplies safetensors bytes.
The default recognizer must work locally without C/C++ dependencies, worker
threads, file access or network access.

[M0.2](../research/online-hwr-survey.md#proposed-baseline-and-comparisons)
proposes three stacked bidirectional LSTMs with 64 units per direction.
A 500-point line needs 3,000 recurrent steps. The convolution control gives
no evidence about the cost of those steps.

## Decision

Use a hand-written Rust forward pass behind `Recognizer` for the first
BiLSTM baseline. Keep the loader, preprocessing and CTC decoder independent
of the matrix kernels. Preserve Flux's input, forget, candidate, output gate
order and single bias per direction. Validate tensor names, dtypes,
dimensions and allocation bounds before packing. Return errors for invalid
inputs. The experiment's synthetic generator and panic-based assertions
belong only in the benchmark.

## Evidence and alternatives

The hand-written BiLSTM had the smallest module (175,241 bytes) and the
lowest peak Wasm linear memory (4,160 KiB). Its 26.883 ms Node median
was close to tract's 27.319 ms, with overlapping trial ranges. tract
required 7,408,800 bytes of Wasm. Burn Flex improved native latency from
21.059 to 17.266 ms, but its Node median was 33.778 ms and its module
was 715,015 bytes. For a shared browser and native engine, the smaller
download and lower memory use justify the native trade-off.

The [survey](../research/rust-runtime-survey.md#results) found agreement
across all four implementations on native and Wasm, including all 199 greedy
CTC tokens. Burn Flex remains an option if M2.2 changes the architecture
enough to warrant a tensor library. Candle's CPU dependency on Rayon needs
a thread and system access audit. tract's fused LSTM works without ONNX
but its native build can include C on AArch64 Linux.

## Consequences

We own kernel correctness, gate packing, state reset and memory reuse.
M3.1 must test an actual safetensors export against the trained Julia model
with a documented tolerance. The seeded benchmark leaves recognition
accuracy and the effects of Flux's fast activations open.

M3.3 must measure cold start, warm latency and peak memory in browsers on
a laptop and phone. Remeasure with the released checkpoint and decoder.
Bidirectional recurrence requires future context, so assess prefix
recomputation separately for M3.4. Revisit this choice if device budgets
are missed or the operator set changes. Any replacement must preserve
parity and meet the same portability constraints. No shared contract changes.
