# 0016 · Dense character spans from a fixed CTC transcript

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17
- Task: [M5.3 follow-up · #55](https://github.com/InkCommons/inkcommons-recognition/issues/55)

## Context

The [beam decoder](0008-ctc-decoding.md) can assign a single point to a
correctly read letter. The [gesture comparator](0014-gesture-comparison.md)
then abstains. A correction can also supply text without any spans.
Neither case justifies relaxing the comparator's trace coverage checks.

## Decision

Offer explicit forced alignment for one line. Keep the highest-probability
CTC path's non-blank frame ranges separate from the estimated ink extents.
Reject missing classes and impossible alignments so every scalar keeps its
offset. On request, use the same mapping for the first beam candidate.
Preserve the default sparse output, all texts, scores and alternatives.

Within each trace, share blank intervals between neighbouring emissions.
Keep whitespace emissions visible without taking ink away from letters.
For a stroke with no letter emission, use horizontal proximity to allow a
delayed dot or bar to refer back to an earlier scalar. The
[architecture guide](../architecture.md#forced-alignment) defines the rules.

For [text-only gesture comparison](../spec/gesture-report.md#text-only-comparison),
withhold feedback on weak emissions, unsupported mark assignments
and uncertain joins. M5.2 can confirm attachment to a word. It cannot
confirm the owning letter. Test whether a plausible alternative split
changes the assessment. Use the reference hand's relative arc lengths
as a check while keeping all reported links independent of that hand.
Demand stability under one-frame shifts before showing findings.

## Consequences

The [v1 result](../spec/recognition-result.md) permits overlapping ranges
and delayed strokes. The recognition schema and profile stay unchanged.
The standalone gesture report moves to v2 to distinguish four new
abstention reasons. Consumers must check the version and character status.
Keep the alignment mode with the host's request and evaluation settings.
Use known truth spans in preference to estimates. Never save estimated
spans as ground truth.

The [fixture study](../../eval/reports/forced-alignment.md) shows that even
random weights can yield complete ink coverage. Withholding uncertain
feedback also hides some genuine differences. Measure both false findings
and missed edits before using this approach with learners.
