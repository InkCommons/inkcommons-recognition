# Architecture

```
          pen input (InkML, editor strokes)
                       │
          crates/inkml ▼  read / write InkML
                     Ink { strokes: [Stroke { points: [Point { x, y, t, pressure }] }] }
                       │
  crates/recognizer    ▼  optional page analysis: select complete lines, retain source maps
                       │
  crates/recognizer    ▼  delayed marks: read late accents, dots and bars after their host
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

## Offline image lines

For a selected upright line, the host supplies RGB8 pixels and a versioned
[`ImageSource`](spec/recognition-result-v2.md). The [image encoder](adr/0021-strip-ctc-format.md)
shares CTC search, alphabet, lexicon and character language model with the
online reader. It returns a separate v2 snapshot with image highlights.

```rust
use inkcommons_recognizer::{decode::BeamOptions, offline::OfflineRecognizer};

let reader = OfflineRecognizer::from_bytes(weights, alphabet)?;
let greedy = BeamOptions { width: 1, ..Default::default() };
let result = reader.recognize(rgb, &source, "fr", greedy)?;
result.validate_for(None, Some(&source))?;
```

For training, `inkrec image-features` runs the same Rust preprocessing
on the [M7.3 line split](datasets/inkcommons-synthetic-images.md).
Julia reads cached strips and exports the convolutional network. See
the [M7.4 report](../eval/reports/m7.4-offline-baseline.md) for reproduction,
test scores and the standalone WebAssembly probe.

## Local writer adaptation

After separate opt-in, create one [writer adapter](adr/0017-writer-sessions.md)
per writer. Keep the base available for comparison on fresh samples.

```rust
use inkcommons_recognizer::{Options, Recognizer, WriterAdapter};

let mut writer = WriterAdapter::new(&base, 1729)?;
writer.add_confirmed(&ink, "été")?;
let step = writer.update()?;
let result = writer.reader().recognize(&query, &Options::default())?;
let saved = writer.export_bytes(); // sensitive, only on explicit request
writer.undo();
writer.import_bytes(&saved)?;
writer.reset();
```

Each update consumes one confirmed sample. The immutable recurrent layers
are shared. Only the linear projection and its bias receive gradients.
See the [session API, limits and provisional byte format](../crates/wasm/README.md#writer-adaptation)
and [Chromium measurements](../eval/reports/m5.1c-writer.md).

## Page analysis

For a single horizontal column, call `page::analyze_page(&ink, page_options)`
for selections alone, or use the same grouping with a line recogniser.

```rust
use inkcommons_recognizer::{page::{recognize_page, PageOptions, Ruling}, Options};

let page_options = PageOptions {
    ruling: Some(Ruling { origin: [0., 20.], slope: 0., spacing: 40. }),
    ..Default::default()
};
let page = recognize_page(&recognizer, &ink, &Options::default(), page_options)?;
for (line, reading) in page.layout.lines.iter().zip(&page.results) {
    reading.validate_for(&ink)?;
    // line.strokes maps local ordinals to page ordinals.
    // reading spans and line.words already use page ordinals.
}
```

The default uses geometry without ruling. Supply a major baseline point,
slope dy/dx and vertical row spacing in ink coordinates after the editor's
page transform. For Seyès use heavy lines only. On uniform grids supply the
intended writing interval. Skipped rows are fine. Inspect `layout.overflow`
and `layout.unresolved` for selections needing review.

For edits, keep a `page::PageRecognizer::new(&recognizer, &options)` and
call `update(revision, &ink, &ids, page_options)` with increasing revisions
and one persistent u64 ID per trace. Replace the whole display for that
revision. Discard stale replies. Start a new reader when the model or options
change. The [page decision](adr/0013-page-analysis.md) describes the cache
and why these readings stay separate from the saved profile.

Writer corrections of the grouping are host overrides keyed by the same
stroke IDs: `apply(Override::ToLine { stroke, anchor })` and `ToWord`
move a stroke into the line or word of another, `Merge { a, b }` joins two
words, `Split { strokes }` detaches strokes into a new word and
`Class { stroke, class }` makes a stroke a drawing or a text line of its
own. `apply` returns a handle for `remove`, which undoes it. Both take
effect at the next `update`, which analyses the page afresh and then
applies the active overrides in order, so the partition depends only on
the ink, its IDs and the override list. An override naming a missing or
empty stroke waits without effect until the stroke exists. Only lines
whose ordered IDs or samples changed are read again, with the same result
as `recognize_layout` on the overridden layout. `apply_overrides` gives
the same layout without a recogniser.

While the writer edits, `preview(revision, &ink, &ids, page_options)`
returns the same layout with cached finals for unchanged lines and the
model's partial `Recognizer::preview` (greedy for CTC models) for the
others, without touching the cache. Call `update` with the same revision
for the finals. Both reject revisions older than the last `update`.
[ADR 0050](adr/0050-page-module-and-edit-latency-budgets.md) sets the
browser module and edit latency budgets. The packaged `recognizer.wasm`
exposes both through `analyzePage` and `openPage` in the
[JS package](../crates/wasm/README.md#pages); see the
[edit latency](../eval/reports/m5.2-page-edit-latency.md) and
[module size](../eval/reports/m5.2-browser-module-size.md) reports.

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

### Delayed marks

Before preprocessing, `CtcRecognizer` moves accents, i dots, t bars and
cedillas written after the rest of a word to just after their host stroke
([spec](spec/delayed-marks.md), [ADR 0024](adr/0024-delayed-mark-reordering.md)).
`Options::mark_order` selects `Off`, `Strokes` (default) or the experimental
`Split`. The step returns a `marks::StrokeOrder` of point ranges and never
edits the ink. Features and frame indices refer to the reordered copy.
Every span and forced alignment is mapped back to the original stroke and
point indices before it is returned. The writer adapter trains on the
default order so that adaptation and recognition read the same frames.

Julia can train in the same order:

```julia
pieces = mark_order(xy, offsets; mode = :strokes)  # 3 × pieces, zero-based
moved, starts = reorder_ink(xy, offsets, pieces)
line = preprocess(moved, starts; config)
```

## BiLSTM-CTC model

The [v1 model format](spec/model-format.md) pairs safetensors weights with
the ordered alphabet. For a seeded CPU example in Julia, with the line above
and an existing ignored `models/` directory, use

```julia
alphabet = ["é", "t", "<blank>"]
model = CtcModel(length(alphabet); seed = 7)
loss = ctc_loss(model, line.features, [1, 2, 1])
metadata = (id = "test/example", version = "1", languages = ["fr"],
            training_commit = "untrained")
save_model("models/example.safetensors", model, alphabet;
           metadata, config = FeatureConfig(step = 0.5))
```

In Rust, the host passes the two files as byte slices. The loader checks
the alphabet digest and model layout before packing the weights.

```rust
use inkcommons_recognizer::{CtcRecognizer, Options, Recognizer};

let recognizer = CtcRecognizer::from_bytes(weights, alphabet_bytes)?;
let result = recognizer.recognize(&ink, &Options::default())?;
```

The recognizer uses the first requested tag matching a supported language
case-insensitively. It applies the stored feature configuration and runs
the full line through both directions of each layer. It uses width 16 with
no lexicon, language model or bonus, and honours `Options.max_candidates`.
Use `recognizer.recognize_greedy(&ink, &options)` for the width-one baseline.
For custom search, use `recognizer.recognize_with_beam(&ink, &options, beam)`.
It shares the encoder with batch and incremental recognition and uses
`options.max_candidates` for the result limit. For direct access to frame
scores, pass `recognizer.log_probs(&line.rows)` and `recognizer.alphabet()`
to the decoder below.

### Incremental recognition

Use one `IncrementalRecognizer` per open line, with the same model and
options throughout. The editor keeps the source traces. See
[ADR 0011](adr/0011-incremental-recognition.md) for the recomputation and
caching policy.

```rust
use inkcommons_recognizer::{IncrementalRecognizer, Options};

let options = Options::default();
let mut session = IncrementalRecognizer::new(&recognizer, &options);
for stroke in &ink.strokes {
    session.add_stroke(stroke.clone());
    if session.ink().point_count() > 0 {
        let preview = session.partial()?;
        // Replace the previous reading for this revision.
        assert!(preview.partial);
    }
}
let result = session.finish()?;
```

`partial()` uses the full current line and greedy decoding, with at most
one candidate. `finish()` consumes the session and returns the exact
`Recognizer::recognize` result for the remaining ink, even if the last edit
had no preview. Use `finish_with_beam(beam)` for the same custom search as
`recognize_with_beam`. Previews always use greedy decoding without sidecars.
Both preview and final calls validate the input. Clear the display on
`Error::EmptyInk`. A failed preview leaves the strokes available for edits.

`remove_stroke(i)` removes the current zero-based stroke. `undo()` pops
the last stroke. Each returns the removed stroke or `None` if absent.
Update the editor's trace mapping when ordinals shift. Every snapshot
references the current `session.ink()`, including empty strokes. Track
request and revision IDs on the host, discard stale replies and start a
new request for edits after finalisation.

As a starting policy, queue each stroke at pen-up and request a preview
after 75 ms of quiet. During continuous writing, service pending edits at
least every 250 ms when idle. Allow one inference at a time and coalesce
pending previews while retaining all edits. On line commit, skip any
queued preview and schedule the final beam away from the drawing thread.
Tune these intervals on the target device using the
[timing procedure](../eval/reports/m3.4-incremental.md).

### Synthetic training

The [M2.2 report](../eval/reports/m2.2-synthetic-baseline.md) records the
local experiment, its data restrictions and exact commands. Build both
`inkcommons-preprocess-ffi` and `inkcommons-eval` in release mode. Run
`julia --project=ml ml/scripts/train.jl --help` for the training options.
Use a new directory under `models/` for each run.

Julia checks the inksynth v1 indexes against the manifest, including base
hand and writer separation. `read_inkml(xml)` passes each UTF-8 document to
Rust's profile reader and copies X/Y, stroke offsets, truth, hand and
language before releasing its owner. `preprocess` uses that geometry and
the feature settings later exported with the model. The ordered alphabet
combines the survey repertoire with the training prompts from the matching
text source. A missing label or infeasible CTC target fails the run.

Flux trains on length buckets. Each direction reads only real frames before
any padding, and each CTC loss stops at the sample's actual length. Julia
uses greedy decoding for validation and calls `inkrec score` for strict CER.
The best checkpoint is the first with the lowest micro-averaged validation
CER. Test profiles are read only after selection. The output includes
`run.json`, the checkpoint and alphabet, Julia's `valid.tsv` and `test.tsv`,
and four small numerical references in `probes.json`. The working files
`refs.tsv` and `hyps.tsv` cover the last validation epoch.

## CTC decoding

`inkcommons_recognizer::decode` turns a complete line into a final
[v1 snapshot](spec/recognition-result.md). The host supplies the original
ink, the M2.1 index map and a flat row-major `T × C` slice of `f32` natural
log probabilities. Each encoder frame needs one source index in writing
order. A subsampling encoder must supply a correspondingly reduced map.
Rows may contain negative infinity for impossible classes. Each row needs
at least one finite entry and no NaN or positive value. The encoder handles
normalisation.

```rust
use inkcommons_recognizer::decode::{Alphabet, BeamOptions, Decoder};

let alphabet = Alphabet::from_bytes(alphabet_bytes)?;
let decoder = Decoder { alphabet: &alphabet, language: "fr", model: &model };
let first = decoder.greedy(&log_probs, &line.index_map, &ink)?;
let options = BeamOptions { width: 16, max_candidates: 5, ..Default::default() };
let ranked = decoder.beam_search(&log_probs, &line.index_map, &ink, options)?;
```

### Files supplied with a model

The host loads bytes locally. Both formats use UTF-8 with LF or CRLF line
endings. A final newline is optional. Preserve spaces and scalar sequences.

- **Alphabet** — One line per encoder column in order, either one unique
  Unicode scalar or the marker `<blank>` exactly once. For example,
  `"é\n<blank>\n \na\n"` places blank at index 1 and space at index 2.
  Line breaks cannot be classes in this format.
- **Optional character model** — `LanguageModel::from_bytes` reads a header
  and zero or more entries. Each line contains two fields separated by one
  literal tab. The header fields are `inkcommons-char-lm-v1` and the fallback
  log probability. Each entry gives the conditional log probability of the
  last scalar given the preceding scalars, followed by the n-gram itself.
  Use finite non-positive natural logs and unique non-empty n-grams without
  tabs or line breaks. For example, the bytes below give `é` a higher score
  after `t` than after an unseen context.

  ```text
  inkcommons-char-lm-v1	-9
  -3	é
  -0.5	té
  ```

  At each new scalar, use the longest matching suffix of the text so far,
  including spaces. `BeamOptions.lm_order` caps the length in Unicode scalars.
  Native Rust defaults to all available orders. The [WebAssembly wrapper](../crates/wasm/README.md#decoding-options)
  defaults to four. Use the fallback when no suffix matches. There are no
  implicit start or end symbols.
- **Optional maths character model** — The same format, read only by
  `inline-math` and `alphanumeric` (`BeamOptions::symbol_lm`). The wrapper
  loads it as `mathLm` and defaults to order five
  ([ADR 0032](adr/0032-per-type-lm.md)).
- **Optional lexicon** — Pass an iterator of words to `Lexicon::new`, for
  example `["été", "chat"]`. The trie matches exact case and punctuation.
  With a lexicon, require complete words separated by single whitespace
  scalars. To admit names or other unknown words, set `unknown_word_penalty`
  to a finite non-negative cost. Charge it once when a word leaves the trie
  or ends at an incomplete prefix.

### Search, confidence and alignment

Greedy decoding chooses the first maximum in each row, collapses adjacent
repeats and removes blanks. Unconstrained width 1 with no language scoring
uses greedy decoding. Other beams merge blank and non-blank path sums for
each distinct prefix before pruning. The default width is 16. The decoder
recomputes the full CTC forward sum for every surviving text, then ranks by
the following score, breaking ties in Unicode scalar order.

```text
S = log P_CTC + lm_weight × sum(log P_LM) + word_bonus × words
    + char_bonus × scalars − unknown_word_penalty × unknown_words
```

Missing terms contribute zero. A word starts at the first non-whitespace
scalar of a run. The character bonus defaults to zero and counts Unicode
scalars including spaces after CTC collapse. Language scores apply only to
new scalars. An empty winning
text, no valid path or zero requested candidates gives an empty list.
Otherwise retain up to `max_candidates` non-empty texts and apply softmax
`exp(S − max S) / sum(exp(S − max S))` over that list. A singleton scores 1.
This measures relative support within this snapshot. See
[ADR 0008](adr/0008-ctc-decoding.md) for the calibration limits.

An [output type](adr/0026-output-types.md) first sets excluded classes to
log zero in every frame, without renormalising, for greedy and beam
decoding alike. Types other than `auto` and `text` drop the lexicon and LM.
They can take a separate character LM (`BeamOptions::symbol_lm`,
[ADR 0031](adr/0031-symbol-lm-for-types-without-words.md)): the WebAssembly
API uses an optional maths LM for `inline-math` and `alphanumeric`, never
for `number` ([ADR 0032](adr/0032-per-type-lm.md)).
With an LM, `log P_LM` of a numeric-class scalar (digits and maths
operators) is `BeamOptions::numeric_log_prob`, ln(1/10) by default, unless
it is a digit right after a letter, and the LM context of later scalars starts after the last such
class-scored scalar. Text without numeric scalars scores exactly as before.

By default, align each beam result with its highest-probability CTC path (Viterbi).
Greedy keeps its chosen path. Map each non-blank run to one character span
and cover the first through last mapped point on each contributing stroke.
Repeated indices can produce overlapping spans. Blank frames have no span.
The decoder checks every snapshot with `validate_for(&ink)`.

### Forced alignment

For a transcript or correction, use the whole original line. If you have
frame scores already, use the exact alphabet and map for those scores.

```rust
let aligned = recognizer.force_align(&ink, "Hello world")?;
let from_scores = alphabet.force_align(&log_probs, &line.index_map, &ink, "Hello world")?;
let ranked = recognizer.recognize_dense(&ink, &options)?;
```

Both alignment calls return `decode::ForcedAlignment` with one entry per
Unicode scalar in each array. No normalisation or lexicon is involved.
Empty text, missing classes, too few frames or no
finite path return errors. The model also rejects empty ink.

- `frames[i]` is the zero-based, half-open non-blank emission run on the
  best path through alternating blanks and target labels. Each frame can
  stay, advance one state or skip a blank between distinct labels.
  Consecutive equal labels require a blank. Ties prefer staying, then
  advancing one state. A tie at the end favours the final blank.
- `confidence` reports how well the model supports the text, so callers
  can drop weak alignments: `frame_margin` is the mean per-frame log
  probability of the forced path minus that of each frame's best class (at
  most 0), and `characters[i]` the mean probability of the scalar's class
  over its run. It is `None` only for paths traced by beam search.
- `spans[i]` estimates the character's full ink. Work separately on each
  stroke represented in the map. Extend the outer emissions to the stroke
  ends and divide intervening frames equally, giving an odd extra frame
  to the earlier scalar. Split skipped original points at the midpoint
  between the adjacent mapped indices. If both indices coincide, both
  characters keep that point. Each contributing stroke has its own range.
- In mixed text, whitespace keeps just its mapped emission ranges and
  does not compete for surrounding ink. A letter can share those points.
  In an all-whitespace target, use the ordinary division rule.
- A trace without a body emission can be a delayed mark. Assign it whole
  to the closest eligible emission in horizontal position, using the
  original x at each middle frame (later middle for even lengths), then
  the earlier scalar on a tie. This assumes one horizontal line. Empty
  traces keep their ordinals. A custom map omitting a trace cannot
  provide a link to it.

`recognize_dense` opts into these spans for the first default beam result
only. It reuses that result's Viterbi path. All scores, texts and remaining
spans stay the same. Ordinary batch, incremental and greedy calls keep
their existing behaviour. See [ADR 0016](adr/0016-ctc-forced-alignment.md).

### Cost

For T frames, C classes, beam width B and maximum prefix length L, greedy
takes O(TC) time and constant working space excluding output. Beam search
tries O(TBC) transitions. Copying strings and merging them in an ordered
map take O((L + 1) log(BC + 1)) worst-case time per transition, with
O(BC(L + 1)) temporary space. Each trie edge costs a logarithmic lookup
in its children. The LM visits at most the maximum n-gram length per
extension. Final forward scoring and Viterbi alignment together take
O(BT(L + 1)) time. Forward scoring uses a rolling row. Viterbi stores one
byte per frame and state, T(2L + 1) bytes for the longest alignment, and
processes one candidate at a time.

For fixed text, checking the matrix takes O(TC) time and Viterbi takes
O(TL) time with T(2L + 1) traceback bytes. Dense alignment rejects a
target requiring more than 64 MiB of traceback. Mapping adds O(T + ML)
time for M strokes without body emissions and O(L) working space beyond
the path and output. This mapping is the extra work for `recognize_dense`.

## Constraints on `crates/recognizer`

- Builds for `wasm32-unknown-unknown`, checked in CI.
- No C or C++ dependencies, no threads, no file system, no network. The host passes bytes in.
- Results are versioned (`RESULT_VERSION`) and link characters to stroke ranges (`Span`, `InkRange`), so editors can highlight, correct and search ink.

## Integration

`inkcommons-core` owns editor-side reading and writing of results (task M4.1). The editors (`inkcommons-plugin`, `inkcommons-obsidian`) load the WebAssembly module lazily and never send ink off the device unless the user opts in to an external backend (task M4.3).

The [WebAssembly package](../crates/wasm/README.md) exposes batch and
incremental line recognition to browsers and Node. [ADR 0010](adr/0010-wasm-package.md)
describes the boundary and [ADR 0012](adr/0012-wasm-sessions.md) covers
session lifetimes. The [device budget](../eval/reports/m3.3-wasm-budget.md)
covers the packaged module, model load and end-to-end recognition.
Hosts can ask for a [debug object](spec/recognition-debug.md) next to a
result ([ADR 0029](adr/0029-recognition-debug-output.md)) to show the
stroke order, normalised points, frame scores, alignment and score terms.

## Gesture comparison

The optional [gesture crate](../crates/gesture/) uses the pinned Cursive
engine to generate a second, aligned line. Pass a final candidate and the
original ink. For M5.2 lines, pass the full page because recognition has
already projected the source ordinals. Check each character's status
before showing feedback. When only the text is known or the spans were
estimated by forced alignment, use `compare_text` with the selected line
and a local model. It checks emission support, uses page analysis to
confirm detached marks and tests whether changing uncertain boundaries
changes the assessment. The [gesture report](spec/gesture-report.md)
gives the reason for each abstention. See [ADR 0014](adr/0014-gesture-comparison.md)
and the [fixture study](../eval/reports/forced-alignment.md) for limitations.
