# 0053 · Test-time augmentation of the final reading

- Status: accepted (2026-12-25, maintainer decision)
- Date: 2026-12-25
- Task: M2.11 recommendation 3, prerequisite p5 ([M2.11 report](../../eval/reports/m2.11-plucoll.md#recommendations-for-m212))

## Context

Test-time augmentation (TTA) reads a line as written and under small
geometric variants, pools the candidates and keeps the text with the best
mean CTC log likelihood over all readings plus the language terms
(exploration report of 2026-12-19, pull request #225). On the PluColl
sessions dev it lowered the CER of the M2.11 candidate by 1.50 points. M2.11
could not use it: the rule made TTA eligible only if the browser module
exposed it and its latency fitted a final-reading budget before the test
reading (prerequisite p5). Until now only `inkrec batch --tta` and
`inkinbox` analysis called it, so a measured TTA figure did not describe
what users get.

Previews must stay fast ([ADR 0011](0011-incremental-recognition.md),
[ADR 0012](0012-wasm-sessions.md)). [ADR 0050](0050-page-module-and-edit-latency-budgets.md)
(proposed, #325) bounds an edit to the final reading of the changed lines
at 200 ms p50 and 400 ms p95.

## Decision

- **One implementation.** `CtcRecognizer::recognize_augmented` in
  `crates/recognizer` stays the only TTA code. The product presets are
  `Tta::Off`, `Tta::Three` and `Tta::Five`, read by
  `CtcRecognizer::recognize_tta` with 4 candidates per reading
  (`TTA_POOL`):
  - `Five`: the plain ink, horizontal stretch ×1.15 and ×0.87, shear +0.15
    and −0.15 about the centroid of the points (`inkrec --tta default`,
    the M2.11 arm);
  - `Three`: the plain ink and the two shears. The subset was fixed from
    the exploration of 2026-12-19 (shears alone 60 errors, stretches
    alone 64, all four 59, base 65), before any PluColl reading of it.
  `inkrec batch` and `multiline-recognize` accept `--tta 5` and `--tta 3`
  for the same lists, and `inkinbox` analysis calls `Tta::Five`.
- **Option.** Wasm requests and sessions (`recognizeInkML`, `recognize`,
  `recognizeFlat`, `recognizeMultiline`, `createSession`) and C text
  requests take `tta: {variants: 1 | 3 | 5}`; absent, `'off'` (JS) or 1
  means off. **Off is the default.** A session applies it only in
  `finish()`, reusing the preview's encoding for the plain reading, and
  never to `preview()`. `debug: true` rejects it.
- **Result v1.** The candidates, spans and scores are those of the reading
  that proposed the chosen text; the first candidate takes at least that
  reading's top score, so scores never increase.
- **Parity.** Tests compare `recognize_tta` with `recognize_augmented`, a
  session's final reading with the batch reading, the Wasm and C options
  with the evaluation kit's call computed natively, and, in
  `scripts/check.sh`, the best texts of `inkrec batch --tta 3|5` with the
  Wasm option on synthetic lines.
- **Final-reading budget.** In a browser on the M3.3 laptop
  proxy, with the released model and the shipped LM decoder, the final
  reading with TTA at most **400 / 700 / 1,500 ms p95** for lines of
  1 / 3 / 8 words, the figures of the [M2.11 plan](../../eval/reports/m2.11-plan.md#browser-budget).
  The TTA reading is a second final reading: the editor shows the plain
  final reading within the ADR 0050 budget, runs the TTA reading in a
  worker when the line is committed or idle, and replaces the text when it
  arrives, unless the line was edited since. ADR 0050's edit budget does
  not apply to the TTA reading.
- **Latency validation.** The budget holds provisionally. Its official
  validation is measured on an idle machine as the last step of the next
  word and line campaign (M2.11 recommendation 7), with the M3.3 harness
  and that campaign's candidate. The shared-host run of the
  [p5 report](../../eval/reports/m2.11-p5-tta.md) is not a budget check.
- **Default:** off. A product that turns TTA on uses **3 variants**. The
  next campaign fixes TTA-3 a priori and selects nothing between plain,
  TTA-3 and TTA-5 on any dev; TTA-5 stays an evaluation option.

## Consequences

- A pre-registered campaign may decode with TTA-3 or TTA-5: the module
  exposes exactly what `inkrec batch --tta 3|5` measures. The rule states
  the decoding before START; the next campaign uses TTA-3, fixed.
- The line module grows by about 16.7 kB raw (+1.88 %) and 5.2 kB gzip.
  The maintainer accepted this size: it stays under the 1,000,000-byte raw
  budget of the browser module (ADR 0050 as amended in #396). A campaign
  whose rule caps the module at "main at START + 1 %" starts from a main
  that already includes this code.
- TTA multiplies the reading cost by about the number of readings. The
  default stays off, so nothing changes for current hosts.
- The same options in the C interface give native hosts the same readings.
