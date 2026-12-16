# M0.7 · Rust inference for online CTC

[Issue #11](https://github.com/InkCommons/inkcommons-recognition/issues/11) ·
[Proposed ADR 0005](../adr/0005-inference-runtime.md) ·
[Benchmark workspace](../../experiments/runtime-survey/)

Measurements and source checks dated 2026-12-17. All package links below refer
to the releases inspected on that date. The constraints come from
[ADR 0002](../adr/0002-online-recognition-rust-wasm.md) and the
[recognizer boundary](../architecture.md#constraints-on-cratesrecognizer).

## Results

**Start with hand-written Rust for a small fixed encoder.** Its module was
167,100 bytes and used the least memory. Burn Flex was fastest in Node,
saving 0.124 ms per line at the cost of 379,899 extra Wasm bytes and 832 KiB
more linear memory. Keep Flex as the first alternative if the trained
architecture needs a wider set of operators or exceeds the device budget.
All eight builds matched both reference checksums across all trials.

| Backend | Release Wasm (bytes) | Native ms | Node Wasm ms | Peak native RSS KiB | Peak Wasm linear KiB | Peak Node RSS KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Hand-written | 167,100 | 0.316 | 0.435 | 2,308 | 1,344 | 57,584 |
| Burn Flex | 546,999 | 0.183 | 0.311 | 2,888 | 2,176 | 61,408 |
| Candle CPU | 622,228 | 0.170 | 0.438 | 3,160 | 2,176 | 61,016 |
| tract-core | 7,380,354 | 0.307 | 0.392 | 10,408 | 1,920 | 89,832 |

Burn's raw Cargo output was **1,006,437 bytes**. The table uses the
module after wasm-bindgen processing and excludes its 5,103-byte JS wrapper.
The other three modules ran directly as built. No wasm-opt pass was applied.

Latency is the median of three process medians. Memory is the largest
reading across those processes. The [native](../../experiments/runtime-survey/examples/native.rs)
and [Node](../../experiments/runtime-survey/bench.mjs) drivers check the
outputs, warm up for 50 calls and time 101 single-line calls with a monotonic
clock. Node uses `--no-liftoff` to skip [V8's baseline compiler](https://v8.dev/docs/wasm-compilation-pipeline).
Each call includes patch construction, tensor conversion, forward pass,
greedy CTC and the token checksum. Wasm timings include the JS call boundary.
Compilation, weight loading, graph optimization, input generation and the
full logit checksum happen outside the timed interval.

Module sizes are uncompressed release bytes including the loader and
benchmark exports, with weights supplied separately. GNU time reports peak
resident set size (RSS) for the whole command, including setup and, for
Wasm, Node and V8. The module's [linear memory](https://developer.mozilla.org/en-US/docs/WebAssembly/Reference/JavaScript_interface/Memory/grow)
can only grow during the run, so its final byte length is its high-water mark. This includes the
stack, static data, allocated pages and unused capacity. It excludes engine
code and the JS heap. Neither measure isolates live tensor allocations.

The CPU was shared. Native medians ranged from 0.164 to 0.252 ms for
Candle and 0.177 to 0.196 ms for Burn. Their ranges overlap, so a native
speed ranking would be premature. The
five-point receptive field exercises matrix kernels and decoding but misses
sequential state updates and quadratic attention costs. Phone performance,
browser startup and accuracy remain open.

## What each option would require

These are API and source checks for a future encoder. Only the operations in
[the benchmark](#workload) were exercised on both targets. A published layer
does not establish numerical parity with Julia or guarantee a thread-free
implementation on every backend.

| Option | LSTM, attention and temporal convolution | Loading safetensors from host memory |
| --- | --- | --- |
| Burn Flex | [burn-nn modules](https://docs.rs/crate/burn-nn/0.22.1/source/src/modules/) include LSTM and BiLSTM, multi-head attention and Conv1d. Test the specific Flex lowering before relying on a higher-level module. | [SafetensorsStore::from_bytes](https://docs.rs/crate/burn-store/0.22.1/source/src/safetensors/store.rs) or convert the two matrices directly to FlexTensor as here. |
| Candle CPU | [candle-nn](https://docs.rs/crate/candle-nn/0.11.1/source/src/) provides LSTM and Conv1d. Use the [CPU attention path](https://docs.rs/crate/candle-nn/0.11.1/source/src/attention/cpu_flash/mod.rs) or compose matmul and softmax. The [sdpa custom op](https://docs.rs/crate/candle-nn/0.11.1/source/src/ops.rs) returns an error on CPU. | [VarBuilder::from_slice_safetensors](https://docs.rs/crate/candle-nn/0.11.1/source/src/var_builder.rs) or construct CPU tensors from decoded values. |
| tract | [Core ops](https://docs.rs/crate/tract-core/0.23.11/source/src/ops/) include an LSTM cell and N-dimensional convolution. The [ONNX frontend](https://docs.rs/crate/tract-onnx/0.23.11/source/src/ops/) handles LSTM and Conv. Attention imports depend on its [transformers feature](https://docs.rs/crate/tract-onnx/0.23.11/source/src/ops/nn/mod.rs). | Map the named arrays to constants in a [typed graph](../../experiments/runtime-survey/src/tract.rs). Safetensors supplies no execution graph. This avoids an ONNX importer and a second model format. |
| Hand-written | [This implementation](../../experiments/runtime-survey/src/hand.rs) covers a fixed Conv1d via patch multiplication, ReLU and projection. LSTM would require recurrence, gate order and state tests. Attention would add masking, stable softmax and scratch-space management. | Read little-endian f32 arrays with the shared [safetensors loader](../../experiments/runtime-survey/src/lib.rs). |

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

## Workload

[Common Rust code](../../experiments/runtime-survey/src/lib.rs) generates one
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
cargo clippy --locked --all-targets -- -D warnings
for backend in burn candle tract; do
    cargo clippy --locked --all-targets --features "$backend" -- -D warnings
done
cargo test --locked
./run.sh target/results 0
```

The [runner](../../experiments/runtime-survey/run.sh) builds the default
hand-written implementation and then each optional feature independently.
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

To repeat a single Burn trial after generating the weights, run the following
commands. For the other three builds the runner skips wasm-bindgen and
passes `-` in place of the JS path.

```sh
export LC_ALL=C RAYON_NUM_THREADS=1 CANDLE_NUM_THREADS=1
cargo build --locked --release --target-dir target/native --example native --features burn
cargo build --locked --release --target-dir target --lib --target wasm32-unknown-unknown --features burn
wasm-bindgen --target web --no-typescript --out-dir target/results --out-name burn target/wasm32-unknown-unknown/release/runtime_survey.wasm
mv target/results/burn.js target/results/burn.mjs
/usr/bin/time -f 'peak_rss_KiB=%M' taskset -c 0 target/native/release/examples/native target/results/toy.safetensors 50 101
/usr/bin/time -f 'peak_rss_KiB=%M' taskset -c 0 node --no-liftoff bench.mjs target/results/burn_bg.wasm target/results/burn.mjs target/results/toy.safetensors 50 101
```

The output directory contains the binaries, input file, `manifest.txt`
(versions, parameters and SHA-256 hashes) and `results.txt` (per-process
summaries). If available, the runner also invokes
`wasm-opt -O3 --all-features` and measures the resulting module separately.
Keep all generated files under the ignored `target/` directory.
