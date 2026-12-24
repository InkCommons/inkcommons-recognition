# 0014 · Compare aligned ink with a school hand

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17
- Task: [M5.3 · #53](https://github.com/InkCommons/inkcommons-recognition/issues/53)

## Context

Readers can agree on the text while disagreeing on the gestures. A writer
can reverse a crossbar or dot a letter before drawing its body. The
[CTC path](0008-ctc-decoding.md) can also leave most of the letter blank.
Treating a short emission as a complete gesture can produce misleading
feedback even for a correct reading.

## Decision

Offer a separate, local Rust library for native and WebAssembly hosts.
Use the workspace pin of Cursive as a second source of labelled ink.
Generate the complete line with the selected hand and explicit seed to
preserve joins, contextual capitals and returns to earlier letters. Use
the planner's pen lifts and scalar indices directly. This preserves the
order and direction semantics of [ICgs](https://github.com/InkCommons/inkcommons-cursive/blob/9bc97a189994a275aac14e375d14781eeaebfa84/docs/icgs.md)
without requiring fonts, shaping or playback timing.

Compare v1 source ranges with the corresponding model ranges. Keep
unassessed characters visible. Abstain on gaps in the coverage of a
referenced trace. Fit size and additional shear across the line, retaining
local deviations. Match strokes within a letter by resampled trajectory
distance in both directions. Report order and direction separately so
a reversed bar can still have a low shape distance.

## Consequences

The [gesture report](../spec/gesture-report.md) is a disposable local
result bound to the same input revision as the reading. No new fields
enter the recognition result or InkML profile. The default recogniser
and its browser package gain no synthesis dependency. The host can
regenerate the reference from the hand, seed, text and versioned pin.
The [forced alignment follow-up](0016-ctc-forced-alignment.md) extends
the original v1 statuses in v2 for comparisons based on text alone.

The [fixture study](../../eval/reports/m5.3-gesture-loop.md) shows why
dense alignment matters. Sparse readings need a separate alignment step
before use with learners. Presets approximate writing traditions and
legitimate variants include different crossbar directions. Teachers should
review the findings and thresholds before using them for instruction.
