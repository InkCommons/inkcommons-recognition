<!--
SPDX-FileCopyrightText: 2026 InkCommons contributors
SPDX-License-Identifier: MIT
-->

# Changelog

## Unreleased

### Added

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
- Added a synthetic-only, same-text empirical aspect-ratio integration control
  for the existing Cursive generator, with explicit provenance and limitations.
- Added a Rust InkML measurement entry point retaining access to the unchanged
  source XML and element and attribute ranges. Metadata semantics are not
  resolved automatically.

This is not a stable interchange contract or a validated population model.
