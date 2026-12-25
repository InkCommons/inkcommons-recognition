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
flags and sizes. `recognizer.wasm` holds line reading and [page editing](#pages).
It is built with the `wasm` Cargo profile (opt-level `s`, LTO, one codegen
unit, abort on panic, stripped) and the `page` feature, then rewritten by
[`scripts/wasm-opt.sh`](../../scripts/wasm-opt.sh), which runs Binaryen
version 133 (`wasm-opt -Oz`). Binaryen is a build tool under Apache-2.0;
none of its code is linked into the module. The script downloads its
release archive once into `~/.cache/inkcommons` and checks its SHA-256, or
uses `WASM_OPT`. The build fails when `recognizer.wasm` exceeds the
1,000,000-byte budget of [ADR 0050](../../docs/adr/0050-page-module-and-edit-latency-budgets.md).
[ADR 0010](../../docs/adr/0010-wasm-package.md) explains the boundary.
See the [measurements and reproduction steps](../../eval/reports/m3.3-wasm-budget.md).

The optional [school replay](../../docs/spec/school-replay.md) uses its own
`school-replay.wasm` and `school-replay.mjs`. Load these only for a school
example. The player runs without recognition weights.

The optional [maths module](#maths) uses its own `math.wasm` and `math.mjs`.
Load these only to read formulas.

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
  The model is validated and packed once. Drop the reader and its sessions
  to release the instance. `reader.memoryBytes` reports Wasm linear memory capacity.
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
- Batch methods return a promise of a parsed [result v1](../../docs/spec/recognition-result.md).
  Errors reject the promise. An empty candidate list is a valid result.
  The first case-insensitive language match wins (default order fr, en).
  The candidate limit defaults to five. A zero limit returns no readings.
  A lexicon, if supplied, constrains the search to complete words.
- Batch calls emit final snapshots only, so `onPartial` is never called.
  An already aborted `signal` rejects the request. Wasm runs synchronously
  and cannot be interrupted mid-call. Use a worker to keep editors responsive
  and discard stale results by input revision.

## Multi-line ink

The line model reads one line. `recognizeMultiline` first splits the ink
into text lines with `lines::segment_lines` (Rust, no model), reads each
line with the same options and joins the best readings with `\n`:

```js
const page = await reader.recognizeMultiline(strokes, { languages: ['fr'] });
page.text;                     // "first line\nsecond line"
for (const { strokes, box, slope, result } of page.lines) {
    // strokes: page stroke indices, in capture order
    // box: [minX, minY, maxX, maxY] of the line's ink; slope: dy/dx, y down
    // result: a recognition result v1 whose spans index the page's strokes
}
```

Lines go from top to bottom. Every stroke with points belongs to exactly
one line; empty strokes to none. Delayed accents, dots, t-bars and
apostrophes join the line of the letter under them, even when written after
the next line. Ink with one line gives one line whose result equals
`recognize`. `debug` and `onPartial` are not supported. The method and its
measurements are in the [M5.2b report](../../eval/reports/m5.2b-multiline.md);
`inkrec recognize … --multiline` prints the same lines natively.

## Pages

`analyzePage` groups a page into text lines, words, drawings and formula
regions ([ADR 0013](../../docs/adr/0013-page-analysis.md)), without a model.
Indices are page stroke indices; strokes are point lists as for `recognize`.
With one host ID per stroke, `overrides` correct the grouping (#324):

```js
const layout = await reader.analyzePage(strokes, {
    ruling: { origin: [0, 0], slope: 0, spacing: 2 },  // optional
    ids, overrides: [{ op: 'merge', a: ids[3], b: ids[4] }],
});
// { lines: [{ strokes, words }], drawings, math, unresolved, overflow }
```

`openPage` starts editing one page per recognizer instance (#325). Each
edit sends the whole page with stable stroke IDs and a revision number:

```js
const page = await reader.openPage({ languages: ['fr'] });
const options = { revision: 7, ids, ruling };
const quick = await page.preview(strokes, options);  // changed lines partial, greedy
const final = await page.update(strokes, options);   // changed lines read with beam
// { layout, results }: one recognition result v1 per layout line
```

Lines whose IDs and samples did not change keep their last final reading.
A revision no newer than the last `update` is rejected as stale, so a
worker host can drop superseded replies ([M5.2 report](../../eval/reports/m5.2-page-edit-latency.md)).
Finals use the batch defaults without sidecars: `openPage` rejects a
recognizer loaded with a lexicon or language models.

## Decoding options

Pass these options to any batch method on the reader or writer adapter,
or to `createSession` for the final reading. With a character LM, the
defaults match the [research preview](../../docs/models/m2.10-preview.md).
Load the matching language file (e.g. `lm/en-4.lm` for English).

```js
const english = await createRecognizer(wasmBytes, { weights, alphabet, lm });
const options = {
    languages: ['en'], maxCandidates: 1,
    beamWidth: 4, lmOrder: 4, lmWeight: 0.35, wordBonus: 1.5, charBonus: 1,
};
const result = await english.recognize(strokes, options);
```

| Option | Meaning | With LM | Without LM |
| --- | --- | ---: | ---: |
| `beamWidth` | Prefixes retained per frame, integer 2–256 | 4 | 16 |
| `lmOrder` | Maximum suffix length in Unicode scalars, integer 1–6 | 4 | Unavailable |
| `lmWeight` | Nonnegative multiplier for LM log probabilities | 0.35 | Unavailable |
| `wordBonus` | Added at the start of each non-whitespace run | 1.5 | 0 |
| `charBonus` | Added per collapsed Unicode scalar, including spaces | 1 | 0 |
| `markOrder` | [Delayed marks](../../docs/spec/delayed-marks.md): `strokes`, `off` or experimental `split` | `strokes` | `strokes` |
| `outputType` | [Output type](#output-types): `auto`, `text`, `number`, `alphanumeric` or `inline-math` | `auto` | `auto` |
| `tta` | [Test-time augmentation](#test-time-augmentation) of the final reading: `'off'` or `{ variants: 1, 3 or 5 }` | off | off |

With `markOrder: 'strokes'` an accent, dot or bar written after the rest of
the word is read just after its host stroke. Spans still refer to the
original stroke indices. Use `off` to read the ink in writing order.

### Test-time augmentation

`tta: { variants: 5 }` reads the line as written and under four small
variants about the centroid of its points (horizontal stretch ×1.15 and
×0.87, shear +0.15 and −0.15), keeps 4 candidates per reading, and returns
the text with the best mean CTC log likelihood over all readings plus the
language terms. `{ variants: 3 }` uses the plain ink and the two shears.
Candidates, spans and scores come from the reading that proposed the text;
the first candidate takes at least that reading's top score. It is the
same code as `inkrec batch --tta 5` and `--tta 3` ([ADR 0053](../../docs/adr/0053-final-reading-tta.md)),
so a figure measured with the evaluation kit is what the module returns.

Use it for the final reading of a line only: it costs one more encoding
and beam search per variant, so about 3 or 5 times a plain reading. Session
previews never use it, `finish()` does, and `debug: true` rejects it.

### Output types

`outputType` limits what a reading may contain ([ADR 0026](../../docs/adr/0026-output-types.md)).

| `outputType` | May emit | Lexicon and LM |
| --- | --- | --- |
| `auto` (default) | Everything in the alphabet | Yes. Digits and operators are scored as one class, so the LM does not turn « 10 » into « lo » |
| `text` | Letters, spaces and word punctuation | Yes |
| `number` | Digits, space and `, . - − +` | Ignored |
| `alphanumeric` | ASCII letters, digits, space and `- / .` | Ignored. Uses the [maths LM](#maths-lm) if loaded |
| `inline-math` | Digits, ASCII letters, operators, relations, brackets and unit signs, in one line | Ignored. Uses the [maths LM](#maths-lm) if loaded |

```js
const amount = await reader.recognize(strokes, { outputType: 'number' });
amount.outputType; // 'number', not serialised: JSON.stringify(amount) is a result v1
```

Without a maths LM, types that ignore the lexicon and LM use the defaults
without an LM (beam 16, no bonuses), and reject `lmOrder` and `lmWeight`.
They allow `greedy: true` even when an LM is loaded. Each result carries the type used
as a non-enumerable `outputType`. Store it with the other decoder settings:
result v1 has no field for it. `OUTPUT_TYPES` lists the accepted names.
A type only removes characters. It cannot read a digit the model never
learned: see the [M2.7 baseline](../../eval/reports/m2.7-digits-baseline.md).
Two-dimensional formulas belong to the separate maths recogniser.

### Maths LM

An optional character LM for `inline-math` and `alphanumeric`
([ADR 0032](../../docs/adr/0032-per-type-lm.md)), trained on the
generated numeric and mixed register. Load it as `mathLm`, next to or
instead of the prose LM:

```js
const reader = await createRecognizer(wasmBytes, { weights, alphabet, lm, mathLm });
const formula = await reader.recognize(strokes, { outputType: 'inline-math' });
```

- Without `mathLm`, nothing changes: these types read without an LM.
- With it, `inline-math` and `alphanumeric` default to beam 16, `lmOrder` 5,
  `lmWeight` 0.35, `wordBonus` 0 and `charBonus` 0.5. The LM scores every
  scalar with its own n-grams (no numeric class). The options override
  these defaults, and `greedy: true` is rejected as with any LM.
- `number` never uses it: the LM joins digit groups (`735 667` →
  `735667`, [M2.7f](../../eval/reports/m2.7f-inline-math-prior.md)).
  `auto` and `text` keep the prose LM.
- The file is `lm/math-5.lm` (2,810,225 bytes); see the
  [M2.7g report](../../eval/reports/m2.7g-per-type-lm.md) for its hash.

Weights and bonuses must be finite float32 values. Negative bonuses are
penalties. Each override is independent. A zero LM weight leaves the bonuses
in effect. The decoder uses the longest matching suffix up to `lmOrder`
in the loaded file. Increasing the cap cannot supply missing n-grams.
For the M2.2 baseline, use `greedy: true` without sidecars or beam options.

The beam bounds the number of alternatives even when `maxCandidates` is
larger. Use `maxCandidates: 1` for the preview's single transcript.
[Scores](../../docs/architecture.md#search-confidence-and-alignment) are
normalised over the returned candidates. Record decoder and sidecar settings
with the model revision.

### Optional comparison with inkrec

After building the package, run from the repository root with the downloaded
preview bundle and fresh output directories. This checks the bundle hashes
and compares default and explicit decoding with native top readings on the
three InkML fixtures and the synthetic test split.

```sh
cargo build --locked --release -p inkcommons-eval -p inkcommons-synth
target/release/inksynth --config data/synth/default.toml --texts data/texts.toml \
  --seed 42 --limit 80 --out data/generated/preview-samples
node crates/wasm/js/preview.mjs target/wasm models/preview eval/fixtures \
  data/generated/preview-samples data/generated/preview-parity
```

## Debug view

Pass `debug: true` to a batch method of the reader to see how a reading
came about ([ADR 0029](../../docs/adr/0029-recognition-debug-output.md)).
The result is the same result v1 as without it. The
[debug object](../../docs/spec/recognition-debug.md) is attached as a
non-enumerable `debug` property, so `JSON.stringify(result)` stays a
result v1. Do not store the debug object with annotations.

```js
const result = await reader.recognize(strokes, { ...options, debug: true });
const { marks, preprocess, frames, alignment, candidates, timings } = result.debug;
for (const c of alignment?.chars ?? []) {
    // c.extent: ink ranges of one character, delayed marks included.
    drawBox(c.char, c.extent);
}
```

It holds the delayed marks found and the recognition stroke order, the
normalised resampled points with the transform from your coordinates and
rough baseline, x-height and slant estimates, per frame the blank
probability and the five best classes with the points behind the frame,
the best path of the winning reading with each character's frames and ink,
each candidate's score terms (optical, LM, numeric class, bonuses, lexicon)
and the time of each stage. Indices refer to your original strokes.

Debug runs use the base reader only: writer adapters and `createSession`
reject the option. Without `debug` nothing changes, in results or in
time. A debug request takes about 3% longer at the median and returns
about 12 kB of JSON for a 125-frame line; see the
[measurements](../../eval/reports/m4.5-debug-cost.md).

## Writer adaptation

Use the [research preview](../../docs/models/m2.10-preview.md)
in a dedicated worker. Ask for explicit, revocable consent before
training. Keep the original ink, confirmed text, derived features,
adapter bytes and personalised revision private. This package runs
locally in memory by default. Compare on fresh prompts
because adaptation can also make recognition worse.

```js
const writer = await reader.createAdapter({ seed: 1729 });
try {
    await writer.addConfirmed(strokes, 'été');
    const { step, index, frames, loss } = await writer.update();
    const personal = await writer.recognize(query, options);
    const base = await reader.recognize(query, options);
    const bytes = await writer.exportBytes(); // only on explicit request
    await writer.undo();
    await writer.importBytes(bytes);
    await writer.reset();
} finally {
    writer.dispose();
}
```

- `addConfirmed(ink, text)` accepts nested strokes, flat ink or an InkML
  string and requires an explicit transcription. XML truth is ignored.
  It queues features and labels after checking the alphabet and CTC
  feasibility, including the extra frames needed for repeated letters.
- Each `update()` consumes one sample and returns the one-based Adam step,
  zero-based index in the pending list before removal, frame count and
  pre-update CTC loss per target scalar. Queue one at a time for ordered
  training. With several pending, the seed (u32, default 1729) and step
  determine a reproducible draw without replacement. Failed updates
  leave the reader, queue and rollback state unchanged.
- `recognize`, `recognizeFlat` and `recognizeInkML` accept the same
  options and sidecars as the base. Changed heads append
  `+writer.<payload SHA-256>` to the base model version. Keep this
  linkable identifier out of telemetry. Incremental sessions use the base.
- `undo()` rolls back one update including Adam state and returns false
  if unavailable. The consumed sample stays discarded. Remaining pending
  samples stay queued. `reset()` clears the queue, history, moments and
  step, restoring exact base results. Neither operation deletes copies
  already exported. `dispose()` closes the adapter and is safe to repeat.
  Reject stale worker messages by generation before calling the wrapper.

Training accepts at most 3 layers, 64 hidden units per direction and
256 classes ([ADR 0028](../../docs/adr/0028-writer-adapter-classes.md)). Limits per sample are 512 KiB of UTF-8 request JSON, 256
strokes, 8,192 points, 512 frames and 1–64 Unicode scalars. Each instance
supports four open adapters, each with up to 28 pending samples and 100
steps per run, including reserved steps for pending samples.

### Rebuilding from a collection

[ADR 0019](../../docs/adr/0019-writer-sample-collections.md) covers
separate consent for sample retention, editing and deletion. The host
owns the collection. Run the following in a worker after consent and
review of the references. The optional `collection.mjs` module runs in
browsers and Node without dependencies or a DOM.

```js
import { readCaptureZip, writeCaptureZip } from './target/wasm/collection.mjs';

const collection = await readCaptureZip(file);
const controller = new AbortController(); // call controller.abort() to cancel
const result = await reader.rebuildAdapter(collection.samples, {
    seed: 1729, epochs: 1, learningRate: 0.003,
    signal: controller.signal,
    onProgress({ completed, total }) { showProgress(completed / total); },
    returnAdapter: true, // request the evaluated ICWA bytes for local comparison
});
showComparison(result.base, result.rebuilt);
if (keepCandidate) await writer.importBytes(result.adapter);

// Only on explicit local export, with a reviewed selection.
const samples = collection.samples.filter(s => !s.excluded);
const zip = writeCaptureZip({ ...collection, samples });
```

- `readCaptureZip(Blob | Uint8Array)` returns `{ list, language, device,
  input, draw, contributor, licenceAccepted, publishable, run,
  samples }`. Each sample has original InkML in `ink`, confirmed `text`,
  `language`, `prompt` and `pointerTypes`. To relabel, change `text` on
  a copy. To merge, review duplicates and conflicts as in ADR 0019.
  Group exports by list and device. `writeCaptureZip` returns a Blob,
  updates truth on a copy and preserves the trace text. For fresh pad
  input pass `{ text, prompt, strokes }` with each stroke containing
  `pointerType` and `points` with numeric `x, y, t, pressure`.
  No storage, download or upload is initiated.
- `contributor` holds the writer's credit and uses from
  [ADR 0025](../../docs/adr/0025-contributor-credit-and-uses.md), for example
  `{ version: 1, credit: 'named', name: 'Zoé M.', uses: { evaluation: true,
  training: false } }`. `credit` is `anonymous` (no `name`) or `named`.
  Both uses `false` is a personal export, not a contribution. Training
  requires evaluation.
  The writer normalises the name to NFC and rejects control or format
  characters, extra spaces and names over 64 characters. Version 1 ZIPs
  have no contributor and read as personal exports: anonymous, no uses.
- `licenceAccepted: true` records the writer's CC BY 4.0 licence as
  `licence` in the manifest, and `publishable` is true when evaluation is
  also allowed. The default writes no licence and `publishable: false`.
  ZIPs without a licence, including version 2 ZIPs written before it, read
  with `licenceAccepted` and `publishable` false. `publishable(contributor,
  accepted)` and `licence` are exported for hosts. See
  [ADR 0025](../../docs/adr/0025-contributor-credit-and-uses.md#licence-in-the-capture-zip-manifest).
- `input: { method, detail?, guessed }` records how the writer wrote, one
  of `inputMethods` (`finger`, `stylus-screen`, `pen-tablet`, `mouse`,
  `trackpad`, `other` with a short `detail`). ZIPs without it read as
  `{ method: 'unknown' }`. Each sample may carry the evaluate
  page's `reading` (text, `errors`, `cer`, model id and revision, output
  type and decoding settings), and `run` summarises an evaluate run (date,
  set, counts, exact matches, CER, threshold). All are optional and
  described in the [contribution protocol](../../docs/data/contribution-protocol.md#input-method-and-readings).
  Writing without one uses those defaults.
- Each written sample records `pressure: { min, max }`, derived from the
  ink's F channel while writing: points with pressure 0 (lift points, such as
  pen up) are left out, and only-zero ink gives 0 to 0. Readers recompute it
  from the ink, so older ZIPs read with the same rule; a stored range that
  still includes lift points (the earlier definition) is accepted. Equal values flag a
  device that reported no pressure.
  Readers check it when present and derive it for older ZIPs.
- `draw: { pool, version, sha256, category, seed, count, ids }` records a
  run drawn at random from the text prompt pools
  ([text-prompts.md](../../docs/data/text-prompts.md)): `category` is one of
  `promptCategories` or `mixed`, and `ids` lists the drawn prompt ids. Each
  sample of such a run may carry `promptId`, `category` and `outputType`
  (all three or none), and `run.categories` breaks exact readings and CER
  down by category. ZIPs without them read with `draw: null`.
  `inkmlDocument(strokes, truth, language)`
  returns one capture-profile document for pad strokes, with `truth`
  already escaped for XML.
- Only the capture page's store-only ZIP32 layout and exact InkML
  template are supported, up to 64 MiB. The reader checks both ZIP
  headers, CRCs, filenames, UTF-8, references, profile and metadata.
  Keep the original file on any error. A valid capture may still contain
  characters or sample sizes unsupported by the model.
- `rebuildAdapter` takes up to 256 samples of the form `{ ink, text,
  excluded? }`. Ink uses the same three representations and limits as
  `addConfirmed`. Excluded entries never train or score. Resolve any
  repeated normalised geometry before training. Every invocation starts
  from the immutable base. Use one job at a time per instance.
- Defaults are shown above except `returnAdapter`, which defaults to
  false. Seed is u32, epochs are 1–5, and the positive float32 learning
  rate is at most 0.01. `holdout` is an integer count up to 64 and
  defaults to one fifth of active samples rounded up. Leave at least one
  training sample. Pass zero explicitly to train on all, including for
  a single sample. Both scores are then null.
- The report includes `training` (sample count), `updates`, `holdout`
  (zero-based input indices), `base` and `rebuilt`. Each score includes
  `exactMatches`, `exactMatchRate` (literal), `edits`, `characters` and
  `cer` (strict, summed counts). Rates are ratios. Both use greedy
  decoding without sidecars. No held-out sample enters any update.
  Only `returnAdapter: true` adds `adapter` as a Uint8Array. Nothing
  is automatically imported or saved.
- The wrapper validates and snapshots the inputs synchronously. Each
  subsequent step calls `onProgress({ completed, total, index, evaluating })`
  after one update or paired reading, using original input indices.
  It periodically yields so cancellation messages can run. An abort
  or thrown callback disposes the job without returning partial results.
  Use an AbortSignal timeout for a host deadline. Cancellation cannot
  interrupt a synchronous Wasm call. Discard stale reports after edits.
- In Rust create `WriterRebuild::new(&base, count, RebuildOptions::default())`,
  call `add_confirmed` for each active entry in order, then `step` until
  `completed == total`. Read `report()` and optionally `export_bytes()`.
  Drop the job to cancel. See the [timing report](../../eval/reports/m5.1f-rebuild.md).

### Adapter files and optional IndexedDB storage

[ADR 0018](../../docs/adr/0018-writer-adapter-v1.md) defines v1.
`exportBytes()` copies the head into a `Uint8Array` (65,132 bytes at
preview dimensions). `importBytes(bytes)` checks version, exact length,
base and alphabet hashes, feature version, dimensions, checksum and
parameter bounds before changing anything. It rejects provisional files.
Import restores predictions, clears the queue, undo and Adam state
and retains the local seed. Only import trusted files. The checksum
detects damage but cannot establish authorship.

Deploy the optional `persistence.mjs` beside `recognizer.mjs`. The build
includes TypeScript declarations for both. Ask separately before saving
and exporting. These bytes derive from personal handwriting. Keep them
on-device unless the writer exports them. Same-origin scripts and users
of the same browser profile can access saved adapters. Keep them off
shared origins and out of logs, telemetry and sync.

```js
import { openAdapterStore, exportAdapterFile, importAdapterFile }
    from './target/wasm/persistence.mjs';

const store = await openAdapterStore();
const writer = await reader.createAdapter();
try {
    // Use an opaque local profile key of 1–128 UTF-16 code units.
    let version = await store.load(profile, writer);
    await writer.addConfirmed(strokes, 'été');
    await writer.update();
    version = await store.save(profile, writer, version);
    // Keep version for the next save. List returns metadata only.
    const entries = await store.list();
} finally {
    writer.dispose();
    store.close();
}
```

- Storage uses the pair of profile and `writer.baseHash` (lowercase
  safetensors SHA-256). A fresh reader on an upgraded base starts
  unadapted. `load` returns the current storage version or null without
  changing the writer if absent. For rollback, load with
  `{ previous: true }` as the third argument. This returns null if there
  is no backup. Save explicitly to make a restored head current.
- Pass null to `save` only for creation. Each save atomically replaces
  the current head and keeps one previous head. Saves and deletes
  reject stale versions with `VersionError`. Reload and ask before
  retrying. On `QuotaExceededError` or unavailable storage, explain
  that the change was not saved and offer in-memory use. The browser
  may evict the entire database.
- `await exportAdapterFile(writer)` returns a local `File` named
  `writer.icwa`. `await importAdapterFile(writer, file)` accepts a
  `File` or `Blob` and only changes memory. Neither helper initiates
  a download, upload or database write.
- On revocation cancel pending work, dispose live writers across tabs
  and workers, and use the base. For **each** matching profile entry
  from `await store.list()`, call `await store.delete(entry)` to remove
  both snapshots, including those for older models. Recheck the list
  after conflicts. Reset alone only clears memory. Original documents
  and previously exported files remain intact.

Run the optional offline browser test with Playwright and its Chromium
installed outside the repository. Use the same synthetic smoke fixture
as the Node checks.

```sh
cargo run --quiet --locked -p inkcommons-wasm --example smoke |
  NODE_PATH=/tmp/pw/node_modules node crates/wasm/js/persistence.cjs target/wasm
```

## Incremental recognition

Create one session per open line. Keep the original ink in the editor.
Each pen-up submits one flat stroke with the same channels as `recognizeFlat`,
without offsets. Empty strokes count towards stroke ordinals.

```js
const line = await reader.createSession(options);
try {
    await line.addStroke({ x: new Float32Array([1, 1]), y: [2, 4] });
    const preview = await line.preview(); // partial === true
    await line.addStroke({ x: [1], y: [1] });
    await line.undo(); // removes the last stroke, returns true
    await line.addStroke({ x: [1], y: [0] });
    const final = await line.finish(); // partial === false
} finally {
    line.dispose();
}
```

- `createSession` snapshots `languages`, `maxCandidates`, `greedy` and the
  [decoding options](#decoding-options), `tta` included.
  Several lines can share one reader. Edits run no inference. `undo()`
  resolves to false on an empty line.
- `preview()` returns a replacement snapshot with at most one greedy
  candidate, ignoring the lexicon and LM. Any edit can change the entire
  reading. Unchanged previews reuse the Rust frame scores. A failed
  preview leaves the line editable. Clear the display if it has no points.
- `finish()` returns exactly the batch result for the remaining ink and
  settings, including any language resources and `tta` (the plain reading
  reuses the preview's frame scores). It consumes the line even on
  error. A preview is optional. Both calls reject if there are no points.
- Always finish or dispose each session to free its ink and cached scores.
  `dispose()` is synchronous and safe to repeat. Other methods reject on a
  closed session. Start a new session to edit a committed line.

### Optional preview scheduling

Use `debouncePreview` in a worker to request a preview after 75 ms of quiet
or 250 ms from the first pending edit, whichever comes first. The optional
second and third arguments override these intervals in milliseconds.
Schedule after each successful edit, including undo. Cancel before finish
or disposal. Keep request and revision IDs on the host to discard stale
replies. See the [scheduling guidance](../../docs/architecture.md#incremental-recognition).

```js
import { debouncePreview } from './target/wasm/recognizer.mjs';

async function readLine(strokes, show, handleError) {
    const line = await reader.createSession(options);
    const timer = debouncePreview(() => line.preview().then(show, handleError));
    try {
        for await (const stroke of strokes) {
            await line.addStroke(stroke);
            timer.schedule();
        }
        timer.cancel();
        return await line.finish();
    } finally {
        timer.cancel();
        line.dispose();
    }
}
```

## Maths

`math.wasm` and `math.mjs` read handwritten formulas into
[maths result v1](../../docs/spec/math-result.md) objects: symbols with
their strokes, relations, canonical LaTeX and MathML ([ADR 0033](../../docs/adr/0033-wasm-math-module.md)).
They need the pair and context models of the M8.8 stroke model. Their
[draft model card](../../docs/models/m8.10-math-preview.md) lists the files
and hashes; they are not on the Hub yet. Check the module against native
Rust with

```sh
cargo run --quiet --locked -p inkcommons-wasm --example math_smoke | node crates/wasm/js/math-smoke.mjs target/wasm
```

```js
import { createMathRecognizer } from './target/wasm/math.mjs';

const maths = await createMathRecognizer(mathWasmBytes, {
    pairs, pairsAlphabet, context, contextAlphabet,
    model: { id: 'inkcommons-math-stroke-model', version: '2026-12-18' },
});
const result = await maths.recognize(selectedStrokes, { maxCandidates: 5 });
result.candidates[0].latex; // 'x ^ { 2 } + 1'
const page = await maths.recognizePage(pageStrokes, { maxCandidates: 1 });
for (const { strokes, result } of page.math) {
    // strokes: page ordinals. result: region-local stroke indices.
}
```

- Supply the four model files as nonempty Uint8Arrays. `model` is written
  to every result and defaults to `inkcommons-math-stroke-model`, `local`.
- `recognize` reads all strokes, in writing order, as one region, for
  example the writer's selection. `recognizeFlat` takes the
  [flat channels](#use) of the line package. Every stroke needs a point.
- `recognizePage` and `recognizePageFlat` run the page analysis (optional
  `ruling`, as in the line package) and return `{ layout, math }`. Each
  `math` entry is a maths InkML annotation region: page stroke ordinals,
  `truth: null` and a result whose stroke indices point into `strokes`.
  Page analysis proposes whole formula lines, grown from signs such as
  `=`, `+`, `<` and stacked fractions. A formula without such a sign is not
  found ([report](../../eval/reports/m5.2-math-regions.md)).
- `maxCandidates` is an integer from 1 to 16 (default 5). Further
  candidates change one uncertain decision of the best reading.
- Optional LaTeX prior (M8.11c): pass `prior`, the bytes of a
  `inkcommons-latex-prior 1` file such as `math/latex-prior.tsv` on the Hub
  (tag `m8.11c-math-prior`), with `priorWeight` (above 0, at most 16; the
  M8.11c dev choice is 0.25). Readings then add combinations of label
  changes of the best reading to their candidates and rescore them by
  `score · exp(priorWeight · mean log prob)`
  ([report](../../eval/reports/m8.11c-rescoring.md)). `reader.priorWeight`
  is the loaded weight or `null`; `{ prior: false }` reads one call without
  it. The prior adds about 11 kB gzip to `math.wasm`.
- Calls are synchronous inside Wasm. Use a worker for interactive editors.

## Private ABI

Each instance owns one model and one byte buffer. Call `reserve(n)` to
obtain a writable offset for exactly n bytes (zero on allocation failure).
Write either the concatenated weights, alphabet, lexicon, maths LM and LM,
then call `load(weightsLen, alphabetLen, lexiconLen, mathLmLen)` once (absent
files have length zero, LM occupies the remainder; a host that passes only
the first three lengths gets 0 for `mathLmLen`), or write the wrapper's UTF-8 request
and call `recognize()`. Both calls return 0 for success or 1 for an error.
Copy `output_len()` bytes from `output_ptr()` before the next request.
Success returns empty bytes for load and UTF-8 JSON for recognition.
Failure returns a UTF-8 message. Always recreate views after memory growth.

The [session ABI](../../docs/adr/0012-wasm-sessions.md) uses the same
status and buffer conventions. Handles are positive u32 IDs local to one
instance. Unknown and closed handles return an error.

| Export | UTF-8 JSON input | Success output |
| --- | --- | --- |
| `session_create()` | Options object without ink | JSON handle |
| `session_add(id)` | Flat channels with offsets `[0, pointCount]` | Empty |
| `session_undo(id)` | None | JSON boolean |
| `session_preview(id)` | None | Partial v1 JSON |
| `session_finish(id)` | None | Final v1 JSON |
| `session_dispose(id)` | None | Empty |

Writer handles occupy a separate namespace. Reset and import return
fresh IDs and invalidate the old ones. Calls with stale IDs fail.

| Export | Input | Success output |
| --- | --- | --- |
| `writer_create(seed)` | None | JSON handle |
| `writer_add(id)` | JSON `{ink, text}` with batch ink encoding | Empty |
| `writer_update(id)` | None | JSON `{step, index, frames, loss}` |
| `writer_recognize(id)` | Batch recognition JSON | Final v1 JSON |
| `writer_undo(id)` | None | JSON boolean |
| `writer_base_hash(id)` | None | 32 raw SHA-256 bytes |
| `writer_export(id)` | None | Binary adapter |
| `writer_import(id)` | Binary adapter | JSON handle |
| `writer_reset(id)` | None | JSON handle |
| `writer_dispose(id)` | None | Empty |

Debug runs ([ADR 0029](../../docs/adr/0029-recognition-debug-output.md)) hold at most one run per instance.
A new start replaces it, and a failed step or the finish releases it.
The wrapper times each call.

| Export | Input | Success output |
| --- | --- | --- |
| `debug_start()` | Batch recognition JSON | Empty |
| `debug_step()` | None | JSON stage name, or empty when all stages ran |
| `debug_finish()` | None | JSON `{result, debug}` after running any remaining stage |

Rebuild handles use a separate namespace with one open job per instance.

| Export | Input | Success output |
| --- | --- | --- |
| `rebuild_create(count)` | JSON seed, epochs, learningRate and optional holdout | JSON handle |
| `rebuild_add(id)` | Same as writer_add | Empty |
| `rebuild_step(id)` | None | JSON completed, total, index, evaluating |
| `rebuild_report(id)` | None | JSON report without adapter |
| `rebuild_export(id)` | None | Binary adapter after completion |
| `rebuild_dispose(id)` | None | Empty |

The maths module uses the same buffer and status conventions.

| Export | Input | Success output |
| --- | --- | --- |
| `load_math(pairsLen, pairsAlphabetLen, contextLen, contextAlphabetLen)` | The four files, then UTF-8 JSON `{id, version}` | Empty |
| `recognize()` | JSON `{flat, maxCandidates, prior, systems}` | Maths result v1 JSON, or with `systems: true` a maths system result v1 for a braced system ([ADR 0052](../../docs/adr/0052-math-systems.md)) |
| `recognize_page()` | JSON `{flat, maxCandidates, ruling}` | JSON `{layout, math}` |

### Optional Formula reader M8.279

The public experiment uses the existing M8.11d model, alphabets and
LaTeX prior (weight 0.25). The reader is built separately and selected
by the host. The feature list in `formula-preview.features` is the build
configuration, including the spatial and late-stroke alternatives. It
excludes the exploratory scope ranking and requires no new weights.

```sh
features=$(cat crates/wasm/formula-preview.features)
cargo test --locked -p inkcommons-recognizer --lib --test page --features "$features"
CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_STRIP=symbols \
CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS="-Clink-arg=--threads=1 -Copt-level=z" \
cargo build --locked --release --target wasm32-unknown-unknown \
    -p inkcommons-wasm --example math --features "$features"
```

With `math-braced-rows`, `recognizePage` can return two equation regions
in top-to-bottom order for a one-stroke left brace. The brace stays in
`layout.unresolved`. Stroke IDs in the region lists refer to the original
page. Each candidate uses its own region's local indices. This preserves
the existing API and does not assemble a system expression.

This is an experimental reader. In a synthetic replay of three template
pairs with repeated styles, brace orders, shears and spacings, both rows
were first and exact on 246 of 300 positive pages. The comparison reader
with the same features except braced rows achieved 74 of 300. The 270
negative controls were unchanged. This replay informed development and
cannot predict accuracy on other handwriting. No changes to the default
model, alphabet, training or test data accompany this source snapshot.
