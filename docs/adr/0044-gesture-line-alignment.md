# 0044 · Line alignment test before text-only gesture comparison

- Status: proposed
- Date: 2026-12-24
- Task: [M5.3 · #53](https://github.com/InkCommons/inkcommons-recognition/issues/53)

## Context

Text-only gesture comparison (`compare_text`,
[ADR 0016](0016-ctc-forced-alignment.md)) links each character to ink by CTC
forced alignment, then withholds letters with weak emissions, unconfirmed
marks or joins that disagree with the school model by more than one frame.
On synthetic ink it gave no false findings but compared only about 30 % of
letters. Most abstentions came from the one-frame join test.

Graphometry ([ADR 0043](0043-graphometry.md), #302) added a line-level
alignment with calibrated acceptance thresholds and a stroke-gap fallback
for separate one-stroke characters. That code only depends on the
recogniser and builds for WebAssembly. Graphometry itself is backend only.

## Decision

- Move the alignment to `inkcommons_recognizer::text_align`. Graphometry
  re-exports it as `inkcommons_graphometry::align`, so its callers do not
  change. The gesture crate uses it without depending on graphometry.
- `compare_text` first aligns a multi-scalar line with the default
  thresholds:
  - a low-confidence alignment without a stroke-gap replacement withholds
    every letter with the new status `rejectedAlignment` and keeps no links;
  - a stroke-gap alignment is exact by construction and is compared like
    supplied spans;
  - an accepted CTC alignment goes through the existing letter checks,
    with joins accepted within two frames (`CONFIDENT_JOIN_FRAMES`)
    instead of one.
- `compare_text_with(.., None)` keeps the previous behaviour for
  comparison.
- The gesture report goes to version 4 for the new status. The
  recognition result and InkML profile stay at v1.

## Consequences

- On held-out synthetic seeds, coverage of unchanged lines rises from
  30.4 % to 38.7 % with no findings on the same hand
  ([report](../../eval/reports/m5.3-gesture-loop.md)). The tolerance was
  chosen on a separate seed. Three frames gave more coverage on that seed
  but also more findings on the wrong letter.
- The line test rejects many perturbed lines. Text-only feedback still
  misses most structural edits (missing dot, dot first, extra lift). Those
  need truth spans or a better alignment.
- The thresholds were calibrated on trained models. A near-uniform
  untrained model can pass the frame-margin test, so the letter checks
  remain necessary.
