# Local recognition in browsers and Node

Build from the repository root with stable Rust, Bash, sha256sum and gzip.
The smoke test also uses Node (24 in CI). No npm install is required.

```sh
rustup target add wasm32-unknown-unknown
./scripts/build-wasm.sh target/wasm
cargo run --quiet --locked -p inkcommons-wasm --example smoke | node crates/wasm/js/smoke.mjs target/wasm
```

Deploy `recognizer.wasm` and `recognizer.mjs` together. The build also writes
`recognizer.d.mts` for TypeScript and `build.txt` with versions, input hashes,
flags and sizes. It runs Binaryen's `wasm-opt -O3 --all-features` when on PATH.
Otherwise the package uses Cargo's stripped release artifact with LTO.
[ADR 0010](../../docs/adr/0010-wasm-package.md) explains the boundary.
See the [measurements and reproduction steps](../../eval/reports/m3.3-wasm-budget.md).

## Use

The host supplies local bytes. No files are fetched by the wrapper. Keep
the original strokes or XML and attach the returned object separately.

```js
import { createRecognizer } from './target/wasm/recognizer.mjs';

// wasmBytes may also be a compiled WebAssembly.Module shared across instances.
const reader = await createRecognizer(wasmBytes, { weights, alphabet });
const options = { languages: ['fr', 'en'], maxCandidates: 3 };
const result = await reader.recognize([
    [{ x: 1, y: 2, t: 0 }, { x: 1, y: 4, pressure: 0.6 }],
    [{ x: 1, y: 0 }],
], options);
const json = JSON.stringify(result);
const flat = await reader.recognizeFlat({
    x: [1, 1, 1], y: [2, 4, 0], offsets: [0, 2, 3],
    t: [0, null, null], pressure: [null, 0.6, null],
}, options);
const fromXml = await reader.recognizeInkML(
    '<ink><trace>1 2, 1 4</trace><trace>1 0</trace></ink>', options);
```

- Supply `weights` and `alphabet` as nonempty Uint8Arrays (Node Buffers work)
  from the [v1 pair](../../docs/spec/model-format.md). Optional `lexicon`
  and `lm` take nonempty UTF-8 bytes. Use one exact word per line (LF or
  CRLF, no whitespace inside words) and the [character LM format](../../docs/architecture.md#files-supplied-with-a-model).
  The model is validated and packed once. Drop the reader to release the
  instance. `reader.memoryBytes` reports current Wasm linear memory capacity.
- `recognize` accepts [core strokes](https://github.com/InkCommons/inkcommons-core/blob/main/src/recognition.ts)
  in writing order. `recognizeFlat` takes number arrays or typed arrays with
  one finite X and Y per point. Time in ms and pressure are optional channels
  of the same length, with null for missing samples. Feature v1 uses geometry
  only. Offsets are nondecreasing point counts from zero through the total.
  Repeated offsets preserve empty stroke ordinals.
- `recognizeInkML` uses the [generic Rust reader](../inkml/src/lib.rs) for
  explicit numeric traces, independently of profile annotations. It never
  uses truth for prediction. The host tracks edits and [validates any
  profile](../../docs/spec/inkml-profile.md) before saving a result.
- All methods return a promise of a parsed [result v1](../../docs/spec/recognition-result.md).
  Errors reject the promise. An empty candidate list is a valid result.
  The first case-insensitive language match wins (default order fr, en).
  Beam width is 16 with up to five candidates by default, hard lexicon
  constraints if present, LM weight 1 and zero word bonus. Set `greedy: true`
  without sidecars for the M2.2 baseline. A zero candidate limit returns
  no readings. Track decoder and sidecar settings with the model revision.
- M3.3 emits final snapshots only, so `onPartial` is never called.
  An already aborted `signal` rejects the request. Wasm runs synchronously
  and cannot be interrupted mid-call. Use a worker to keep editors responsive
  and discard stale results by input revision.

Exposing the [incremental Rust session](../../docs/architecture.md#incremental-recognition)
is a follow-up. It borrows the model and request options across edits. A JS
binding needs to keep both alive until finish or cancellation and define how
the final search uses optional language resources.

## Private ABI

Each instance owns one model and one byte buffer. Call `reserve(n)` to
obtain a writable offset for exactly n bytes (zero on allocation failure).
Write either the concatenated weights, alphabet, lexicon and LM, then call
`load(weightsLen, alphabetLen, lexiconLen)` once (absent files have length
zero, LM occupies the remainder), or write the wrapper's UTF-8 request
and call `recognize()`. Both calls return 0 for success or 1 for an error.
Copy `output_len()` bytes from `output_ptr()` before the next request.
Success returns empty bytes for load and UTF-8 JSON for recognition.
Failure returns a UTF-8 message. Always recreate views after memory growth.
