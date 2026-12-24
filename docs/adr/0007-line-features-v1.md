# 0007 · Line features v1

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17

## Context

The [online handwriting survey](../research/online-hwr-survey.md#proposed-baseline-and-comparisons)
recommends three channels for the first CTC model. Training and recognition
need identical geometry and stroke boundaries. Editors need to map alignments
back to the [original ink](../spec/recognition-result.md#spans-and-source-ink).

## Decision

Use `FEATURES_VERSION = 1` for the following operations on a copy of one line
in writing order. Record the full `FeatureConfig` alongside model weights.

1. With y increasing downwards, subtract `baseline × x` from y, then
   `slant × corrected_y` from x. Both slopes default to zero. Callers supply
   measured slopes when available. Estimating a slope from a short mark could
   erase the angle of the mark itself.
2. Translate the corrected bounding box to the origin and divide both axes
   by its height. Use width for flat lines and leave coincident points at
   the origin.
3. Resample each stroke independently at arc length intervals of `step`
   (default 0.05). Keep both ends of a moving stroke. A stationary stroke
   emits its first point once. Empty strokes emit nothing and keep their
   original ordinal.
4. Emit float32 rows `(Δx, Δy, stroke_start)`. The first row is `(0, 0, 1)`.
   Each subsequent stroke starts with the displacement from the previous
   stroke's endpoint and a flag of 1. Other rows have a flag of 0. Time
   and pressure do not contribute to v1.
5. Map each row to a zero-based unsigned 32-bit pair `(stroke, point)` in
   the original input. Use the nearer endpoint of the interpolated segment,
   choosing the earlier endpoint on a tie.

## Consequences

Different rows can reference the same source point. Decoders must use the
index map when constructing half-open ink ranges. No source trace changes.
Reject unsupported versions, invalid parameters, non-finite coordinates,
unrepresentable indices or displacements, and lines above one million rows.
The row limit bounds work for tiny steps and extreme aspect ratios.

[ADR 0002](0002-online-recognition-rust-wasm.md) puts this implementation in
Rust. The [training interface](../architecture.md#line-preprocessing) exposes
the same rows and indices to Julia, one frame per column.
