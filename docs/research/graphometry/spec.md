<!--
SPDX-FileCopyrightText: 2026 InkCommons contributors
SPDX-License-Identifier: MIT
-->

# EARS requirements and roadmap (draft)

## Must

- When a supported InkML document is analyzed, the engine shall report the
  source document and trace references, preserving the original file.
- When coordinates are present but their physical scale is not verified, the
  engine shall label geometry in source units rather than mm.
- When time/pressure channel units or reliability are unverified, the engine
  shall report dependent measures as unavailable with a reason, not zero.
- If a point coordinate is non-finite, the engine shall reject the stroke.
- When source traces have no identifiers, the engine shall retain their ordinal.
- When a real corpus is used, the protocol shall require its approved use and
  split by writer where feasible before fitting a population model.
- When output is generated, the system shall identify synthetic channels and
  record its seed, method and inputs; it shall not imply human provenance.

## Should

- Where time units and clock semantics are explicitly verified, estimate
  kinematics with a stated preprocessing method and validity conditions.
- Where segmentation is supplied, use its source ranges; otherwise abstain
  from symbol-specific metrics or label estimation and its uncertainty.
- Provide deterministic streaming JSONL and explicit metric definitions;
  investigate Arrow/Parquet, QUDT, UCUM and W3C PROV before standardization.

## Could

- Support pressure/tilt after calibration metadata, multiscale descriptors,
  dimensionality reduction, conditional models and Wasm visualizations.

## Won't claim in the first slice

- Population fidelity, identifiable inverse Sigma-Lognormal parameters,
  meaningful pressure units, independent real-corpus generalization or a
  recognition benefit from synthetic generation.

## Sequencing

M0 inventory and literature; M1 catalogue and definitions; M2 basic geometry
and channel validity; M3 versioned interchange; M4 corpus summaries; M5
conditional statistical model; M6 generator adapter; M7 independent fidelity;
M8 writer-disjoint HTR ablation; M9 local browser. Each depends on the review
and test results of the previous phase; an end-to-end synthetic-only spike may
precede M4 but is not evidence for the research question.

## First-slice metric definitions (version 0.1.0)

For trace samples `(x_i,y_i)` in their given order, the axis-aligned bounding
width and height are `max(x)-min(x)` and `max(y)-min(y)`. Polyline length is
`sum hypot(x_i-x_(i-1), y_i-y_(i-1))`; straightness is the endpoint distance
divided by that length. The latter is unavailable for zero length. No pen-up
jump is included. These descriptors are sensitive to sample density, noise,
quantization and coordinates; they are not a smoothed ground-truth curve length.
They require no character segmentation. Geometry uses an explicit placeholder
`source_unit`, which is not an assertion of a UCUM unit. Uncertainty is not
estimated in this slice. Frame transformations and calibration are not applied.


## Explicit per-trace timing (experimental)

When the caller explicitly confirms that every T sample in a trace uses the
stated unit and consistent local clock, duration is `(t_last - t_first)` after
converting to seconds; estimated mean speed is polyline length / duration.
Times must be finite, complete and strictly increasing with at least two points.
The parser does not verify units, transformations or source precision. A
separate trace may have an independent clock; inter-trace pauses are never
inferred. No absolute calibration of spatial units or uncertainty is implied.
