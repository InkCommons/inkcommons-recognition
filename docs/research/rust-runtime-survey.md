# M0.7 · Rust inference for online CTC

[Issue #11](https://github.com/InkCommons/inkcommons-recognition/issues/11) ·
[Proposed ADR 0005](../adr/0005-inference-runtime.md) ·
[Benchmark workspace](../../experiments/runtime-survey/)

Measurements and source checks dated 2026-12-17. All package links below refer
to the releases inspected on that date. The constraints come from
[ADR 0002](../adr/0002-online-recognition-rust-wasm.md) and the
[recognizer boundary](../architecture.md#constraints-on-cratesrecognizer).

## Results

**Use hand-written Rust for the proposed three-layer BiLSTM.** The 175,241-byte
module used the least memory and had a warm Node median of 26.883 ms per
500 points. tract was close at 27.319 ms with a module over 42 times as
large. Burn Flex saved 3.793 ms natively but took 6.895 ms longer in Node.
The convolution alone would have suggested a Node speed advantage for
Burn that did not carry over to the recurrent workload.

### BiLSTM baseline

| Backend | Release Wasm (bytes) | Native ms | Node Wasm ms | Peak native RSS KiB | Peak Wasm linear KiB | Peak Node RSS KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Hand-written | 175,241 | 21.059 | 26.883 | 4,956 | 4,160 | 62,984 |
| Burn Flex | 715,015 | 17.266 | 33.778 | 7,068 | 5,184 | 70,096 |
| Candle CPU | 920,302 | 22.933 | 40.434 | 7,052 | 5,760 | 66,896 |
| tract-core | 7,408,800 | 17.338 | 27.319 | 12,796 | 5,376 | 93,784 |

The three Node process medians ranged from 24.4–36.1 ms for hand-written
Rust, 33.5–35.1 for Burn, 39.8–46.3 for Candle and 23.4–39.3 for tract.
The overlapping ranges make a speed ranking between hand-written Rust
and tract unreliable. Module size and peak memory favour hand-written
Rust across all trials.

### Convolution control (secondary)

| Backend | Release Wasm (bytes) | Native ms | Node Wasm ms | Peak native RSS KiB | Peak Wasm linear KiB | Peak Node RSS KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Hand-written | 167,834 | 0.313 | 0.412 | 2,284 | 1,344 | 59,476 |
| Burn Flex | 547,075 | 0.274 | 0.313 | 2,868 | 2,176 | 63,372 |
| Candle CPU | 624,640 | 0.255 | 0.523 | 3,044 | 2,176 | 63,036 |
| tract-core | 7,381,319 | 0.424 | 0.508 | 10,524 | 1,920 | 93,716 |

Both workloads were measured with the same harness. The tables use
the runnable Burn modules after wasm-bindgen, excluding the 5,103-byte JS
wrapper. Burn's raw release sizes were 1,181,886 bytes for the BiLSTM
and 1,006,538 for the convolution. The other three modules ran directly
as built. No wasm-opt pass was applied.

### How to read the results

Latency is the median of three process medians. Memory is the largest
reading across those processes. The [native](../../experiments/runtime-survey/examples/native.rs)
and [Node](../../experiments/runtime-survey/bench.mjs) drivers check the
outputs, warm up for 50 calls and time 101 single-line calls with a monotonic
clock. Node uses `--no-liftoff` to skip [V8's baseline compiler](https://v8.dev/docs/wasm-compilation-pipeline).
Each call includes tensor conversion, the forward pass (including patch
construction for the convolution), greedy CTC and the token checksum. Wasm timings include the JS call boundary.
Compilation, weight loading, graph optimization, input generation and the
full logit checksum happen outside the timed interval.

Module sizes are uncompressed release bytes including the loader and
benchmark exports, with weights supplied separately. GNU time reports peak
resident set size (RSS) for the whole command, including setup and, for
Wasm, Node and V8. The module's [linear memory](https://developer.mozilla.org/en-US/docs/WebAssembly/Reference/JavaScript_interface/Memory/grow)
can only grow during the run, so its final byte length is its high-water mark. This includes the
stack, static data, allocated pages and unused capacity. It excludes engine
code and the JS heap. Neither measure isolates live tensor allocations.

The CPU was shared. These are warm full-line timings on one machine. Browser startup, phone performance, incremental recognition and
accuracy remain open.

## What each option would require

These are API and source checks for a future encoder. Only the operations in
[the benchmarks](#workloads) were exercised on both targets. A published layer
does not establish numerical parity with Julia or guarantee a thread-free
implementation on every backend.

| Option | LSTM, attention and temporal convolution | Loading safetensors from host memory |
| --- | --- | --- |
| Burn Flex | [burn-nn modules](https://docs.rs/crate/burn-nn/0.22.1/source/src/modules/) include LSTM and BiLSTM, multi-head attention and Conv1d. Test the specific Flex lowering before relying on a higher-level module. | [SafetensorsStore::from_bytes](https://docs.rs/crate/burn-store/0.22.1/source/src/safetensors/store.rs) or convert the matrices and biases directly to FlexTensor as here. |
| Candle CPU | [candle-nn](https://docs.rs/crate/candle-nn/0.11.1/source/src/) provides LSTM and Conv1d. Use the [CPU attention path](https://docs.rs/crate/candle-nn/0.11.1/source/src/attention/cpu_flash/mod.rs) or compose matmul and softmax. The [sdpa custom op](https://docs.rs/crate/candle-nn/0.11.1/source/src/ops.rs) returns an error on CPU. | [VarBuilder::from_slice_safetensors](https://docs.rs/crate/candle-nn/0.11.1/source/src/var_builder.rs) or construct CPU tensors from decoded values. |
| tract | [Core ops](https://docs.rs/crate/tract-core/0.23.11/source/src/ops/) include an LSTM cell and N-dimensional convolution. The [ONNX frontend](https://docs.rs/crate/tract-onnx/0.23.11/source/src/ops/) handles LSTM and Conv. Attention imports depend on its [transformers feature](https://docs.rs/crate/tract-onnx/0.23.11/source/src/ops/nn/mod.rs). | Map the named arrays to constants in a [typed graph](../../experiments/runtime-survey/src/bilstm/tract.rs). Safetensors supplies no execution graph. This avoids an ONNX importer and a second model format. |
| Hand-written | These implementations cover [BiLSTM](../../experiments/runtime-survey/src/bilstm/hand.rs) and [Conv1d](../../experiments/runtime-survey/src/hand.rs) with a CTC head. Attention would add masking, stable softmax and scratch-space management. | Read little-endian f32 arrays with the shared [safetensors loader](../../experiments/runtime-survey/src/lib.rs). |

### Portability, licensing and upkeep

The release dates below come from the crates.io index (`pubtime`). They show
recent publication activity, without promising future support. Licence entries
apply to the named crates. Review the final transitive graph and attribution
requirements when integrating.

* **[Burn Flex 0.22.1](https://crates.io/crates/burn-flex/0.22.1)** · 2026-10-20 ·
  MIT OR Apache-2.0. [Flex](https://docs.rs/burn-flex/0.22.1/burn_flex/)
  supports native SIMD and Wasm SIMD128. Use the backend directly, defaults
  off, SIMD on, with [gemm](https://docs.rs/crate/gemm-common/0.19.0/source/src/lib.rs)
  feature detection enabled via `std`. This avoids Flex's optional Rayon pool.
  The low-level API saves dependencies but couples the adapter to backend
  changes. [burn-ndarray](https://crates.io/crates/burn-ndarray/0.22.1) is
  deprecated in this release.
* **[Candle Core 0.11.1](https://crates.io/crates/candle-core/0.11.1)** · 2026-10-31 ·
  MIT OR Apache-2.0. Its [manifest](https://docs.rs/crate/candle-core/0.11.1/source/Cargo.toml)
  enables Wasm SIMD in gemm and includes Rayon even with defaults off.
  [CPU matmul](https://docs.rs/crate/candle-core/0.11.1/source/src/cpu_backend/mod.rs)
  selects serial gemm at one thread. Other [pool and CPU detection paths](https://docs.rs/crate/candle-core/0.11.1/source/src/utils.rs)
  need auditing. Environment settings in a benchmark cannot enforce the
  recognizer's thread and I/O constraints for downstream applications.
* **[tract-core 0.23.11](https://crates.io/crates/tract-core/0.23.11)** · 2026-11-27 ·
  MIT OR Apache-2.0. [tract-linalg](https://docs.rs/crate/tract-linalg/0.23.11/source/src/wasm/mod.rs)
  has dedicated SIMD128 matrix kernels. Its [build script](https://docs.rs/crate/tract-linalg/0.23.11/source/build.rs)
  uses the Rust `cc` build helper for assembly on x86-64 and can compile
  C kernels on AArch64 Linux. The experiment restricts this dependency to
  x86-64 Linux and wasm32. Neither measured target links a C/C++ inference library.
  Check any change in architecture or release. Core also declares Rust 1.91,
  above the [root workspace](../../Cargo.toml)'s 1.85.
* **Hand-written** · [project MIT](../../LICENSE). Plain Rust loops allow compiler
  vectorisation with the same target flags. No architecture-specific kernels
  to port. We own every new operation and its tests. The only direct
  dependency is [safetensors 0.8.0](https://crates.io/crates/safetensors/0.8.0)
  (Apache-2.0, 2026-06-09), shared across the four builds.

## Workloads

### Three-layer BiLSTM

The [primary benchmark](../../experiments/runtime-survey/src/bilstm/mod.rs)
implements the [M0.2 baseline](online-hwr-survey.md#proposed-baseline-and-comparisons)
at batch size one. There are 500 synthetic triples (Δx, Δy, stroke_start).
Initial displacement is zero and every 25th index starting at zero marks
a stroke start. These are generated features, without resampling or InkML I/O.
Each layer starts with zero hidden and cell states in both directions. The
backward pass writes to the original time index. Each step of the next layer
consumes the concatenated 64 forward and 64 backward outputs. A biased
128-to-160 projection supplies logits to the same greedy CTC decoder as the
convolution. The 160 classes include blank 0.

**Weight layout.** Use the [Flux LSTMCell equations and gate order](https://github.com/FluxML/Flux.jl/blob/fff15318a5e1e27c1a4277589b37292065d131fc/src/layers/recurrent.jl#L406-L448).
Each layer (0–2) and direction (`forward`, `backward`) has
`Wi[256,d]`, `Wh[256,64]` and **one** `bias[256]`, with input widths
3, 128 and 128. For example, `0.forward.Wi` has 256 rows and three columns.
Vertically stack input, forget, cell candidate and output (IFCO), 64 rows
each. Apply sigmoid to the three gates and tanh to the candidate. The cell
update is `c = f * c_prev + i * candidate`, with `h = o * tanh(c)`.
The head has `head.weight[160,128]` and `head.bias[160]`. The keys are
local to this experiment. Store logical arrays in row-major safetensors
order, so a Julia exporter must account for Julia's column-major storage.
The reader checks shapes and packs weights for row-vector products at load.

**Execution.** Each adapter computes `Wi x + bias` for the whole line in
one direction, then adds `Wh h_prev` inside the sequential loop. This
requires 3,000 recurrent steps and 125,696,000 matrix multiply-accumulates
per line, excluding gate arithmetic. The following differences matter
when interpreting the numbers.

- [Hand-written](../../experiments/runtime-survey/src/bilstm/hand.rs) uses
  Rust loops over contiguous weight rows and fixed arrays for both states.
- [Burn Flex](../../experiments/runtime-survey/src/bilstm/burn.rs) slices
  the four gates and uses Flex matmul, sigmoid, tanh and elementwise ops.
- [Candle](../../experiments/runtime-survey/src/bilstm/candle.rs) uses CPU
  tensors and implements sigmoid as `1 / (1 + exp(-x))` with core operators.
  Both tensor adapters pay for conversions between Rust slices and tensors
  inside the loop. These results apply to the adapters shown here.
- [tract](../../experiments/runtime-survey/src/bilstm/tract.rs) builds a
  typed graph for each affine transform and recurrent step. Core exposes
  [LstmEpilogue](https://docs.rs/crate/tract-core/0.23.11/source/src/ops/lstm_cell.rs)
  directly, so no ONNX import is needed. Its fused activation and state update
  expects IOFC. Reorder the rows of both matrices and the bias by block
  indices 0, 3, 1, 2 once at load time.

**Fixture and agreement.** Xorshift32 seeds 7 and 11 generate the weights
and input deltas respectively. For weights, subtract 15.5 from the top five
bits and divide by 128. Multiply the first layer's input weights by four
and divide all biases by 64 to keep the untrained model sensitive to the
input. The 20 tensors contain 253,088 f32 parameters (1,012,352 bytes).
The 1,584-byte header including its length brings the file to 1,013,936 bytes.
Its SHA-256 is `a0739c06c82ae1bcc0e608e7d350b0a726b060957f0106201ebe26b4fb25d31f`.

Before timing, the runner uses separate processes to dump logits and
[compare](../../experiments/runtime-survey/examples/native.rs) every value
against native hand-written Rust. It rejects absolute error above 1e-6,
non-finite differences or any mismatch in the collapsed token vectors.
All eight builds matched all 199 tokens (FNV-1a `51135ff0`). The maximum
absolute error over 80,000 logits per build was 1.071021e-8 (Candle Wasm).
The unit tests also check the first two reverse steps against direct
row-major equations and verify state reset between lines. Cross-backend
agreement on synthetic arrays leaves parity against a trained Julia
export to M3.1, including Flux's fast activation approximations.

### Convolution control

[The control](../../experiments/runtime-survey/src/conv.rs) generates one
synthetic line of 500 points with four channels. Batch size is one. All four
implementations use the same zero-padded, stride-one 1D convolution. Each row
of the patch matrix concatenates five adjacent points. Multiply the resulting
500 × 20 matrix by a 20 × 64 kernel, apply ReLU, then multiply by a 64 × 64
projection. There are no biases. This gives 32,000 logits and 2,688,000
multiply-accumulates. Greedy CTC takes the first maximum per frame, merges
repeats and removes blank 0. Softmax would leave the argmax unchanged.

The native generator serializes 5,376 f32 weights into a 21,648-byte
[safetensors](https://docs.rs/safetensors/0.8.0/safetensors/) file. The
host passes its bytes to Rust, which checks names, dtype and shapes. Xorshift32
uses seed 7 for weights and 11 for inputs. Taking the top five bits, subtracting
16 and dividing by 64 keeps products and sums exactly representable here.
The file SHA-256 is
`d1ebd4adde9669520e66322dbbbf491d1ea13054f8ce248f38e879de05eaa86a`.
The harness checks FNV-1a digests of all little-endian logits (`6b231a1a`)
and decoded token IDs (`f962781b`). No dataset, trained checkpoint,
handwriting, network service or accuracy evaluation is involved.

## Reproduction

Measured on an Intel Pentium Gold 8505, Linux 6.18.15 x86-64, logical CPU 0.
Rust 1.98.1 (48a229cea, LLVM 22.1.8), Cargo 1.98.1 (797e8a9bc), Node
24.7.0 (V8 13.6.233.10-node.26), wasm-bindgen-cli 0.2.130,
Bash 5.2.15, util-linux taskset 2.38.1
and GNU time 1.9. Neither Wasmtime nor Binaryen's `wasm-opt` was installed.
Run from the experiment directory so Cargo reads its local
[configuration](../../experiments/runtime-survey/.cargo/config.toml).

```sh
cd experiments/runtime-survey
rustup target add wasm32-unknown-unknown
cargo install --locked wasm-bindgen-cli --version 0.2.130  # if missing
cargo fmt --check
for backend in "" burn candle tract bilstm bilstm,burn bilstm,candle bilstm,tract; do
    cargo clippy --locked --all-targets --features "$backend" -- -D warnings
done
cargo test --locked
cargo test --locked --features bilstm
./run.sh target/bilstm 0 bilstm
./run.sh target/conv 0 conv
```

The [runner](../../experiments/runtime-survey/run.sh) builds each backend
independently. The `bilstm` feature selects the recurrent model. Without it
Cargo builds the original convolution. Use separate output directories.
The [lockfile](../../experiments/runtime-survey/Cargo.lock) pins transitive
versions. Release uses opt-level 3, symbol stripping, abort on panic and
no explicit LTO. Native uses the default target CPU. Wasm enables
`+simd128` and selects the unsupported entropy backend for transitive
`getrandom` users. The workload never requests entropy. The
[Node driver](../../experiments/runtime-survey/bench.mjs) loads the hand-written,
Candle and tract modules directly and checks for zero imports. Only Burn
requires wasm-bindgen here. Its processed module imports JS helpers for
externref table initialization and throwing exceptions. Symbol stripping
causes a wasm-bindgen warning about the missing target features section.
The processed module passed the same checksum tests. All inference runs in Rust.

To repeat a single Burn BiLSTM trial after generating the weights, run the following
commands. For the other three builds the runner skips wasm-bindgen and
passes `-` in place of the JS path.

```sh
export LC_ALL=C RAYON_NUM_THREADS=1 CANDLE_NUM_THREADS=1
cargo build --locked --release --target-dir target/native --example native --features bilstm,burn
cargo build --locked --release --target-dir target --lib --target wasm32-unknown-unknown --features bilstm,burn
wasm-bindgen --target web --no-typescript --out-dir target/bilstm --out-name burn target/wasm32-unknown-unknown/release/runtime_survey.wasm
mv target/bilstm/burn.js target/bilstm/burn.mjs
/usr/bin/time -f 'peak_rss_KiB=%M' taskset -c 0 target/native/release/examples/native target/bilstm/bilstm.safetensors 50 101
/usr/bin/time -f 'peak_rss_KiB=%M' taskset -c 0 node --no-liftoff bench.mjs target/bilstm/burn_bg.wasm target/bilstm/burn.mjs target/bilstm/bilstm.safetensors 50 101
```

The output directory contains the binaries, input file, `manifest.txt`
(versions, parameters and SHA-256 hashes) and `results.txt` (per-process
summaries). The BiLSTM run also saves logits and `parity.txt`. If available,
the runner invokes
`wasm-opt -O3 --all-features` and measures the resulting module separately.
Keep all generated files under the ignored `target/` directory.
