# 0049 · Stroke evidence for text-only gesture comparison

- Status: accepted (2026-12-25, maintainer decision)
- Date: 2026-12-25
- Task: [M5.3 follow-up · #319](https://github.com/InkCommons/inkcommons-recognition/issues/319)
- Implementation: [#380](https://github.com/InkCommons/inkcommons-recognition/pull/380) (on main)

## Context

Text-only gesture comparison (`compare_text`,
[ADR 0044](0044-gesture-line-alignment.md)) missed almost every
stroke-structure edit on held-out synthetic lines: 0 % recall for a
missing i dot and for an extra lift in l, 2.3 % for a dot written first.
Truth spans found all of them. The forced links could not say which letter
an unexpected or missing stroke belongs to:

- a dot written before its word made the line alignment fail (67 % of
  lines rejected): the model was trained on marks written after their
  letter;
- without the dot, the i had one stroke where the model has two, so the
  mark check withheld it (`unconfirmedMark`);
- a split l had two strokes where the model has one, withheld in the same
  way, and the join projection then measured along the wrong stroke;
- the remaining letters with a stable order or count finding were
  withheld because a minor slant or shape finding changed under the
  alternative split.

The issue suggested three routes: page-analysis confirmation, a mark-aware
forced alignment (`MarkOrder::Split`) or stroke counts per word.
`MarkOrder::Split` only moves marks written later than their letter.
Join checks also need the frames in writing order (see
[delayed marks](../spec/delayed-marks.md)). It does not help a mark
written first.

## Decision

After an accepted line alignment only (`compare_text`; `compare_text_with(..,
None)` is unchanged):

- **Marks written first.** `marks::early_marks` in the recogniser finds a
  small stroke written before the stroke under it. The line test and the
  evidence read the ink with each such mark just after its host. Links
  are mapped back to the original strokes before comparison, so the
  letter still shows the order it was written in.
- **Line stroke count.** A count difference is assigned to a letter when
  the line has exactly one stroke more or less than the model and only
  that letter's count differs. Page analysis must agree: one mark fewer
  for a missing stroke, or the expected marks and a body continuing on the
  next stroke for an extra lift. Every linked mark must be nearest to its
  own letter's body. The letter stays out of the line fit. For an extra
  lift, joins are projected along both strokes together.
- **Structure only.** A letter whose geometry changes under the
  alternative split keeps the stroke count, order and lift findings found
  under every split, with the new status `structureOnly`.
- Each character gets `strokeEvidence` (`earlyMark`, `lineStrokeCount`),
  stating which of these assigned its strokes. The gesture report goes to
  version 5. The recognition result and InkML profile stay at v1. The C
  interface passes the report through unchanged.

No new numeric tolerance is introduced. The mark limits are those of
[delayed marks](../spec/delayed-marks.md). The rules were developed on
seed 1 of `gesture_eval` only.

## Consequences

- On held-out seeds 2 and 3 (m2.10-preview), recall rises from 2.3 % to
  41.7 % for a dot written first, from 0 % to 33.3 % for a missing dot and
  from 0 % to 25.0 % for a split l. Every finding falls on the perturbed
  letter. Unchanged lines still give no findings, with the same 38.7 %
  coverage ([report](../../eval/reports/m5.3-gesture-loop.md)).
- When the model puts an extra lift at a letter boundary, no letter count
  differs and the lift is still withheld. Two changes in one line are
  withheld too.
- `structureOnly` rows have findings but no measurements. Consumers must
  accept version 5 and the new key.
- The rules come from synthetic ink written by the same engine as the
  model. Thresholds and rules need teacher review and consented
  handwriting before use with writers.
