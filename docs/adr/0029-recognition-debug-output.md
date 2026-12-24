# 0029 · Recognition debug output

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-18
- Task: M4.5 (debug view for the demo site and the Obsidian plugin)

## Context

The maintainer asked for a debug mode on the demo site and in the Obsidian
plugin, so that users and contributors can see how handwriting recognition
works: boxes around letters, delayed marks, what the network outputs per
frame and why one reading beat another.

[Result v1](0003-recognition-result-v1.md) is a closed contract shared with
`inkcommons-core`. It has candidates, normalised scores and sparse character
spans, but no preprocessing, frame scores, alignment frames or score terms.
Adding them to v1 would need a new contract version, and none of them
belongs in stored annotations: they are large, model specific and only
useful while looking at one request.

WebAssembly has no clock without imports, and the package has no imports
([ADR 0010](0010-wasm-package.md)). Rust cannot time its own stages there.

## Decision

1. **A separate debug object, not a result field.** A request option
   `debug: true` on the reader's batch methods (`recognize`,
   `recognizeFlat`, `recognizeInkML`) returns the usual result v1 with a
   [debug object](../spec/recognition-debug.md) attached as the
   non-enumerable `debug` property, as `outputType` is attached
   ([ADR 0026](0026-output-types.md) §5). `JSON.stringify` still writes a
   valid result v1, and the result is identical to the one without
   `debug`. Writer adapters and incremental sessions reject the option.
2. **A diagnostic format, not a contract.** The debug object has its own
   `version` (1) and a specification in `docs/spec/`, but it is not shared
   with `inkcommons-core`, has no JSON schema and must not be stored with
   annotations. Hosts check `version` and may break on a new one. Changing
   it needs no ADR, only a version bump, the spec, the typings and the
   tests in the same pull request.
3. **Content.** For one line:
   - **model**: id, version, alphabet and blank column;
   - **request**: the decoder settings actually used after defaults and the
     output type, including greedy or beam, LM and lexicon use, and the
     class mask of the output type;
   - **marks**: delayed marks detected, their host strokes and the
     recognition order as pieces of original strokes;
   - **preprocess**: the normalised, resampled points the features are
     computed from, the affine transform from input coordinates, the
     original point behind each sample, and display estimates of the
     baseline, x-height and slant;
   - **frames**: per CTC frame, the blank probability and the five most
     likely other classes before the mask, and the original points it
     covers. Frame `t` is resampled point `t` (the encoder does not
     subsample);
   - **alignment**: for the best candidate, each character's frame run on
     the winning Viterbi path, the points those frames sample (the result
     v1 span) and the dense extent of forced alignment, which attaches
     delayed marks and fills blank gaps;
   - **candidates**: per result candidate, the CTC log likelihood under the
     mask (`optical`) and each weighted language term (LM, numeric class,
     word and character bonuses, lexicon penalties). Their sum is the
     unnormalised beam score; result v1 scores are its softmax over the
     candidates;
   - **timings**: milliseconds per stage, measured by the JavaScript
     wrapper.
   Stroke and point indices always refer to the original ink, as in
   result v1.
4. **Staged calls, no change to plain recognition.** Rust exposes
   `CtcRecognizer::debug_run`, a `DebugRun` with one `step` per stage
   (marks, preprocess, encode, decode, report), and `recognize_debug`.
   Decode reuses the plain decoder unchanged, so results match bit for
   bit. The WebAssembly package adds `debug_start`, `debug_step` and
   `debug_finish`; the wrapper calls `debug_step` once per stage and
   times each call with `performance.now()`. The plain `recognize` export
   and its JavaScript path do not change and never run debug code.
5. **Estimates are labelled as such.** Feature v1 normalises the bounding
   box height and corrects only the baseline slope and slant configured in
   the model metadata, which are zero for every published model. The
   baseline, x-height and slant in the debug object are estimated for
   display from the normalised points; the model does not use them.

Alternatives considered:

- *Result v2 or a v1 extension*: debug data is not an annotation, and a
  contract change would force `inkcommons-core` to version large,
  model-specific fields.
- *A separate debug build of the package*: no size cost for hosts that never
  debug, but both target hosts want the toggle, and the Obsidian plugin
  would have to embed two modules.
- *Host-side reconstruction*: the host cannot see resampling, mark
  reordering, frame scores or score terms.
- *A clock import*: breaks the import-free package and its integrity checks.

## Consequences

- The site and the plugin can draw character boxes, delayed marks,
  normalised ink, a frame strip and a candidate table from one request.
- Plain recognition is unchanged in results and latency; the debug code
  costs 76 KB raw and 23 KB gzip in `recognizer.wasm` (about 10% and 8%),
  and a debug request costs about 3% more time at the median
  ([measurements](../../eval/reports/m4.5-debug-cost.md)).
- The debug object can change without touching shared contracts. Hosts
  pin a package version, as they already do for the model.
