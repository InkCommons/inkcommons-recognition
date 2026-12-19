# 0035 · Line features v2: the first row starts from a virtual pen origin

- Status: proposed
- Date: 2026-12-19
- Task: M2.9 (real handwriting: delayed marks and shapes)
- Result (M2.9): with the same data, the "start" arm (version 2) gave no
  gain over version 1, and the rule chose the version 1 arm. Version 2
  stays available in the format; no published model uses it. See
  [the M2.9 report](../../eval/reports/m2.9-real-delayed-marks.md).

## Context

[ADR 0007](0007-line-features-v1.md) defines the line features as
Δx, Δy and a stroke-start flag per resampled point. A new stroke encodes
the pen lift as the jump from the previous point. The first row has no
previous point, so its displacement is zero: the first character of a line
is the only one whose starting position the model never sees.

In M2.9 the maintainer's real numbers lost their leading digit: 365 read
as 65, 2026 as 026, 31415 as 1418, and a single 7 as nothing. The M2.8
CTC model emits each character at the first frame of its stroke, and for
the first character that frame holds only the start flag. Measured
locally on the private Evaluate captures (aggregates only, see the
[M2.9 report](../../eval/reports/m2.9-real-delayed-marks.md)):

- every leading digit the model missed was read when its strokes were
  moved to the end of the line (5 of 5);
- setting the first row, without retraining, to the approach from a point
  a quarter of the line height left of the line box, at its bottom, read
  the first digit in 30 of 30 samples instead of 24;
- the same change hurt cursive words, which the model never saw that way,
  so it needs training.

On synthetic test sets the first character is also wrong two to three
times as often as the others (numeric: 1.8% against 0.6%).

## Decision

1. Feature version **2** is version 1 with one change: the first row's
   Δx, Δy is the displacement of the first resampled point from a virtual
   pen origin, `START_ORIGIN = (-0.25, 0)` in normalised line units,
   where x is measured from the left of the line box and y from the bottom
   of the resampled line. The stroke-start flag, the index map, every other
   row and the normalisation are unchanged.
2. `features_version = "2"` in the safetensors metadata selects it. The
   recogniser, the WebAssembly wrapper and the Julia FFI accept 1 and 2
   and reject anything else. Version 1 stays the default, so every
   published model reads exactly as before.
3. A model trained with version 2 must be read with version 2. The
   metadata carries the version, so hosts need no option.
4. M2.9 trains version 2 as its own arm, warm-started from the M2.8
   checkpoints, so the effect is measured against a version 1 arm trained
   on the same data.

## Consequences

- No result contract or InkML change: spans still map frames to the
  original points.
- Writer adapters are tied to the weights they were trained on, as model
  cards already say: an adapter made for a version 1 model does not apply
  to a version 2 model.
- The virtual origin is a fixed convention. Another origin would be a new
  version.
