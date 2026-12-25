<!--
SPDX-FileCopyrightText: 2026 InkCommons contributors
SPDX-License-Identifier: MIT
-->

# Changelog

## Unreleased

### Changed

- Letter shapes: letter boundaries move to the join (between the middles of
  the aligned runs), and instances are averaged after DTW barycentre
  alignment. Means no longer wash out arches under alignment noise.
- `engine::shape_model` clamps mode variances to the engine's limit
  (`MAX_MODE_VARIANCE`) instead of dropping the writer's letter.

### Added

- `coherence`: overlap of consecutive letters, body-height CV, ascender and
  descender ratios and m/n arch counts of a line of ink.

- `engine`: a style profile turned into Cursive engine settings. Letter
  templates (allographs, mean shapes, modes; drawn in the writer's own stroke
  structure from 5 instances) and connection rates per pair (with class
  fallback) come from the profile. Global parameters (slant, baseline angle, proportions, width, word
  spacing, variation, baseline jitter, speed, pauses, pressure level) are
  fitted to its measures. The inkinbox preview uses it. Cursive is pinned at
  the revision with style profiles.
- `fidelity`: generated against real ink of the same text, by mean DTW
  distance per letter in x-heights and line measure differences; the
  `style_fidelity` example scores the preview on synthetic writers.
- Text-to-ink alignment (`align`): CTC forced alignment with confidence
  thresholds, a strict stroke-gap fallback and rejection otherwise;
  `inkinbox graphometry profile` aligns training samples before building the
  profile. Synthetic accuracy report and `align_eval` example.
- inkinbox **Style profiles** page: one writer at a time (own ink; contributors
  only for captures recorded under notice 1.2 or later with training allowed,
  in the page and in `inkinbox graphometry profile`), profile computed from training
  routes, summary, letter shapes, joins and marks, download from the page, and an
  in-memory test preview with the engine's global parameters fitted to the
  profile; signatures and names refused.
- Style profiles: `profile::build` (format `inkcommons-style-profile` v1, ADR
  0043) and an offline HTML report in French or English; `inkinbox graphometry
  profile` reads one writer's training-routed captures and writes mode 600 files.
- Experimental source-coordinate polyline measurements and versioned JSON
  report with original trace references and explicit unavailable channels.
- Native one-file InkML example, JSON Schema and research/protocol draft.

- Added a local, model-free JavaScript/Wasm measurement adapter with bounded
  input and a native/Wasm parity check.
- Added TypeScript declarations and a strict compile-only client check.
- Added unsmoothed signed and unsigned polyline turning-angle estimates,
  with explicit abstention on degenerate or directionally ambiguous cases.
- Added caller-attested per-trace duration and estimated polyline mean speed,
  with strict timestamp checks and source-unit provenance.
- Added a Rust InkML measurement entry point retaining access to the unchanged
  source XML and element and attribute ranges. Metadata semantics are not
  resolved automatically.

This is not a stable interchange contract or a validated population model.

### Added (style)

- Style definitions version 2: `baseline_angle`, with slant and word boxes
  measured in the baseline frame. The `roundtrip` example gains `--capture`
  (rotation, resampling, jitter) and `--hands` (three school hands).

- `style` module: line style measurements, definitions version 1, and a
  synthetic-only `roundtrip` example (ADR 0043, section 5a).

### Removed (before any release)

- The same-text empirical aspect-ratio control of the first draft: it kept
  individual measured ratios in a profile and wrote a measured value into
  synthetic InkML, against ADR 0043. The synthetic round trip of ADR 0043
  replaces it.

### Fixed

- `schema/style-profile.v1.json`: a `low_n` or `unavailable` shape was
  rejected because the shape condition sat beside `unevaluatedProperties`;
  it now sits in `allOf`. The accepted documents are otherwise unchanged.
