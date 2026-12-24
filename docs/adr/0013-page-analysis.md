# 0013 · Source stroke groups for a single column

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17
- Task: [M5.2 · #50](https://github.com/InkCommons/inkcommons-recognition/issues/50)
- Amended by: [ADR 0034](0034-whole-formula-regions.md), whole-formula maths regions

## Context

A writer can dot an earlier word after starting a new line. Capture order
alone then gives the wrong selection. Splitting recognition into words
would also change the context seen by the [line model](0011-incremental-recognition.md).
The [survey](../research/page-analysis-survey.md) recommends a local
graph before preprocessing.

## Decision

Analyse an immutable editor-selected column in Rust. Keep a partition of
page stroke ordinals in memory. Report text lines in reading order, word
selections within them, drawing and maths regions, unresolved strokes and
a flag when the neighbourhood search was truncated. Retain every empty
ordinal. Treat the host's transformed major baselines as soft evidence.

Use a bounded grid search plus capture neighbours. Estimate scale from
the median height of curved strokes, falling back to positive non-flat
heights. Score links by lower band, overlap, gap and capture distance.
Reject merges that spread the band's extremes too far apart. Split words
by horizontal gap in local height units. Revisit small marks against
nearby bodies, abstaining on close scores. Start with large closed
contours and stacked fractions as the only non-text detectors.

Give each line to the existing recogniser once, in capture order. Validate
the local snapshot, translate every candidate's stroke indices to page
ordinals and validate again. Preserve point offsets and line-local text
offsets. Word selections can disagree with decoded spaces.

On edits, rebuild the partition. Reuse a final local reading only for the
same ordered stable IDs and identical samples under fixed model and
options. Remap even reused readings. Undo advances the revision. The host
discards replies superseded in transit.

## Consequences

The [v1 result](0003-recognition-result-v1.md) and [InkML profile](0006-inkml-profile-v1.md)
stay unchanged. Multiple simultaneous readings remain editor state.
The edit cache retains one revision of text ink and results. The fixed
neighbour budget bounds graph storage linearly in stroke count and can
miss distant or crowded links. Scale changes, rotated layouts and ambiguous
non-text ink need more evaluation. Keep the Wasm measurement export out
of the default line package pending [size and accuracy review](../../eval/reports/m5.2-page-analysis.md).
