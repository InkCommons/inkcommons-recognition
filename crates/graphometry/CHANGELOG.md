<!--
SPDX-FileCopyrightText: 2026 InkCommons contributors
SPDX-License-Identifier: MIT
-->

# Changelog

## Unreleased

### Fixed

- `schema/style-profile.v1.json` lists the `n_of` units of the page and
  line layout measures (definitions version 4): `line_pairs` (line
  spacing) and `pages` (margin and size drift down a page). Profiles built
  since then failed the schema; a test now checks every `n_of` and
  `status` of a built profile against the schema.

### Changed

- Style definitions version 6. Letter shapes keep only tops and bottoms that
  stand 0.1 x-height above (below) the path on both sides as DBA landmarks:
  a wobble of the barycentre no longer takes each instance's extreme point
  and deepens at each iteration. Version 5 profiles are recomputed.
- `engine::shape_model` smooths the mean and the mode vectors
  (`engine::smooth`, Savitzky-Golay over five points, ends kept) and caps
  each mode at `MAX_MODE_SD` (0.15 x-height per point) under
  `MAX_MODE_VARIANCE`. A returned stem or an accent no longer jumps from
  its place, and existing profiles lose their point-to-point wobble.
- Cursive pin: later strokes of a template keep their place on the first;
  in a writer's own structure, short strokes above the body are marks
  scheduled like the hand's, and the next letter joins on from a returned
  stem that ends low on the right.
- Letter shapes: letter boundaries move to the join (between the middles of
  the aligned runs), and instances are averaged after DTW barycentre
  alignment. Means no longer wash out arches under alignment noise.
- `engine::shape_model` clamps mode variances to the engine's limit
  (`MAX_MODE_VARIANCE`) instead of dropping the writer's letter.

### Added

- `stroke.tremor` (`LineStyle::tremor`, `style::tremor`): micro-tremor of
  a line's strokes. `coherence::Coherence` gains the line's `tremor` and its
  word-internal letter `boundaries` (joined or lifted).
- The preview's coherence line shows the generated stroke tremor and
  connection rate against the profile's, and the connection rate of the
  most frequent bigrams of the text against the profile's joins.
- `tests/regenerate.rs`: profile, then generate, on synthetic writers
  (tremor, a 0.9 connection rate with a two-stroke d, tall accents).
- `layout::net_of`: `write_page` applies only the line-scale layout the
  engine lines do not already have. The word baseline spread combines in
  quadrature with the lines' own (`sqrt(max(0, target² − own²))`); the bow
  and the size change along the line are the target less the lines' own
  median. Defaults add nothing. A writer flatter than the engine's jitter
  is no longer overshot.
- `layout`: `LayoutStyle` from a profile's `layout` (or drawn per page from
  a population's between-writer distribution), with neutral defaults named
  in `defaults`, and `write_page`, which lays engine lines out as a page:
  line spacing, margins and their drift, size drift down the page, baseline
  bow, word baseline offsets, size change along the line. A layout written
  and measured again comes back at every scale (`tests/layout.rs`).
- Measure definitions version 5: word baseline offsets are measured around
  the bowed baseline. Recompute stored profiles.
- `page`: page measures of multi-line aligned samples (line spacing, left
  margin and its drift, line length, right edge, x-height drift down the
  page). `style::LineStyle` gains `baseline_bow`, `word_offset_sd` and
  `size_slope`. The profile `layout` section holds them (ADR 0043, 3.7);
  page measures are `unavailable` (`no_multiline_sample`) without a
  multi-line sample, and populations pool them like any other group.
- Measure definitions version 4 (`STYLE_VERSION`): multi-line samples are
  aligned and measured line by line, so their line measures change, and the
  layout section is new. `population::pool` refuses a profile of other
  definitions (`current_definitions`), and inkinbox shows "recompute
  needed" for it and refuses to compare it. Recompute stored profiles.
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
