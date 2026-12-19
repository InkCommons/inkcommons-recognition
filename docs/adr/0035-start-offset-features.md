# 0035 · Line features v2: the first row starts from a virtual pen origin

- Status: rejected
- Date: 2026-12-19
- Task: M2.9 (real handwriting: delayed marks and shapes)

## Context

[ADR 0007](0007-line-features-v1.md) defines the line features as
Δx, Δy and a stroke-start flag per resampled point. A new stroke encodes
the pen lift as the jump from the previous point. The first row has no
previous point, so its displacement is zero. The first character of a
line is the only one whose starting position the model never sees.

In M2.9, the maintainer's real numbers often lost their leading digit.
The M2.8 CTC model emits each character at the first frame of its
stroke, and for the first character that frame holds only the start
flag. These measurements were made locally on the private Evaluate
captures, aggregates only (see the
[M2.9 report](../../eval/reports/m2.9-real-delayed-marks.md)):

- every leading digit the model missed was read when its strokes were
  moved to the end of the line (5 of 5);
- setting the first row, without retraining, to the approach from a point
  a quarter of the line height left of the line box, at its bottom, read
  the first digit in 30 of 30 samples instead of 24;
- the same change hurt cursive words, which the model had never seen that
  way, so it needed training.

On synthetic test sets, the first character is also wrong two to three
times as often as the others (numeric: 1.8% against 0.6%).

## Proposal

The proposal was a feature version 2, the same as version 1 with one
change:

- The first row's Δx, Δy is the displacement of the first resampled point
  from a virtual pen origin, `(-0.25, 0)` in normalised line units. x is
  measured from the left of the line box, and y from the bottom of the
  resampled line.
- `features_version = "2"` in the safetensors metadata selects it.

M2.9 trained it as its own arm ("start"), on the same data as the
version 1 "delayed" arm. Both arms warm-started from the M2.8
checkpoints, three seeds each.

## Decision

Rejected by the maintainer after the M2.9 run. The line-feature format
stays at version 1. The recogniser, the Julia FFI and the model format
accept version 1 only, as before M2.9.

The M2.9 measurements, validation unless stated, three seeds pooled:

- **No gain over the delayed data alone.**
  - Mean CER of the six M2.9 views: 3.24% for version 2, against 3.17%
    for version 1 on the same data. M2.8 was at 5.16%.
  - Leading character wrong: 2.58% against 2.67% (M2.8: 5.21%). The
    delayed data alone already halves it.
  - Version 2 is slightly worse on most other views.
- **Two per-seed gate failures.** Alone, the start arm fails the
  leading-character gate on seed 17 and the accented-capitals gate on
  seed 27. The delayed arm passes every gate on every seed.
- **Weighted score of the decision rule:** 0.0518 for version 2, against
  0.0513 for version 1. The rule chose the version 1 arm.
- **Private ink, seed 27, local aggregates:** both arms read every
  leading digit of the maintainer's 30 numbers. Version 2 is worse on
  words (24.26% CER on the maintainer's 50 words, against 21.69%).

## Consequences

- No model, result contract or InkML change. `ml/scripts/m29.jl` refuses
  the start arm. It runs only from commit `70d040d`, the commit of the
  M2.9 run.
- The idea can be reopened, as a new feature version and a new ADR. That
  needs evidence that the first row still costs accuracy once the
  training data covers delayed strokes, for example a leading-character
  rate clearly above that of the other positions in a later model.
