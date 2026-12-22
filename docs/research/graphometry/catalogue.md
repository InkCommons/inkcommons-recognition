<!--
SPDX-FileCopyrightText: 2026 InkCommons contributors
SPDX-License-Identifier: MIT
-->

# Measurement catalogue and readiness

This is a research catalogue, not a claim that the metrics exist or are
validated. All segmentation-dependent metrics require explicit annotations or
an identified, uncertainty-bearing estimator. `source_unit` is a placeholder,
not an assertion that the coordinate frame is calibrated.

| Family / levels | Candidate measurements | First-slice status and prerequisites |
| --- | --- | --- |
| Point, stroke geometry | Arc length, bounds, aspect ratio, tortuosity, hull, occupancy, moments, density. | Polyline arc length and axis-aligned width/height implemented; straightness is endpoint displacement divided by length. Others open; zero denominators unavailable. |
| Differential geometry | Tangent, curvature, inflection, extrema, turning, bending energy, multiscale descriptors. | Experimental sums of signed/unsigned polyline turns are available without smoothing; orientation and exact reversals are explicitly qualified. Continuous curvature, extrema, inflections and multiscale descriptors remain unimplemented; require a validated smoothing and sampling protocol. |
| Stroke structure | Stroke count, endpoints, geometric crossings, junctions, loops, retracing, lifts and order. | Trace ordinal and point count only. A 2D crossing does not imply a trajectory connection; the input may omit or reorder strokes. |
| Line, word and symbol | Baseline and angle, x-height, ascender/descender, slant distribution, spacing. | Not implemented. Explicit line, word and character annotations or a validated estimator; report failures and direction conventions. |
| Time / kinematics | Pen-down/up time, pauses, velocity, acceleration, jerk, peaks, asymmetry and speed-curvature. | Caller-attested unit enables per-trace duration and estimated polyline mean speed; absent, incomplete, duplicate, decreasing or non-finite times are unavailable. Other metrics need declared clocks, sufficient resolution and preprocessing. Clocks across traces may differ. |
| Pressure and stylus | Pressure distribution/gradient, speed/curvature relation, tilt and azimuth. | Unavailable. Preserve channel units and calibration, lift state and device provenance; do not compare uncalibrated F as physical pressure. |
| Expression | Symbol proportions, offsets, fraction/radical structure, delimiters, matrices and relation graph. | Not implemented. Need provenance-bearing symbol ranges and layout/SymLG annotations; Recognition `crates/math` supplies existing graph concepts. |
| Corpus / writer / session | Empirical distribution, quantiles, covariance, within/between variation. | Not implemented. Approved data and sample hierarchy required; observations from one writer are not independent population replicates. |
| Raster | Shape, contours, skeleton, image moments. | Not implemented. Report pixel resolution and rendering conditions. Time, force and original order are unobservable from a static image. |

## Comparison candidates

Univariate distances (e.g. empirical Wasserstein, KS and JS) and multivariate
MMD/correlation differences answer different questions; sampling, standardization,
missingness and confidence intervals must be specified. DTW, Fréchet and
Hausdorff are not interchangeable: their treatment of correspondence, ordering
and outliers differs. None alone establishes realism or downstream benefit.
Uncertainty, sensitivity and independent human review are outstanding.
