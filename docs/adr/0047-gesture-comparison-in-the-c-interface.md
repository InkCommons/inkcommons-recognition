# 0047 · Gesture comparison in the C interface

- Status: proposed
- Date: 2026-12-25
- Task: [#361](https://github.com/InkCommons/inkcommons-recognition/issues/361)

## Context

Native hosts such as InkCommons.jl reach recognition and synthesis through
the C interface ([ADR 0045](0045-native-c-interface.md),
[ADR 0046](0046-synthesis-in-the-c-interface.md)). They also need the
per-letter gesture report of `crates/gesture`
([ADR 0014](0014-gesture-comparison.md), report v4), with the shared line
alignment of [ADR 0044](0044-gesture-line-alignment.md) when only the text
is known. The report needs the same text model as recognition, which the
engine handle already holds.

## Decision

- Add `inkcommons_compare_gesture` to `crates/capi`. The request is
  `{version, ink, text, hand, seed, spans, settings}`. The reply is the
  report v4 JSON of `crates/gesture`, unchanged, with its own `version`.
- With `spans`, call `inkcommons_gesture::compare` with those links (for
  example InkML truth spans); the engine may be null. Without them, call
  `compare_text` with the engine's text model: the line goes through
  `text_align::align` and the abstention checks of the report.
- `settings` is the writer and mark settings of the report, deserialised
  with its own schema, so the report's `settings` field round-trips.
- The function is added to ABI version 1 as `inkcommons_synthesize` was:
  hosts look the symbol up and report an older library.
- `examples/perturbations.rs` of `crates/gesture` writes the controlled
  perturbations of its tests (reversed bar, swapped dot, split stroke,
  missing dot, continuous bar, distant bar, short ascender, sheared line,
  distorted path) as InkML. With the existing `gesture` example, it is the
  native reference of host parity tests.

## Consequences

- `crates/capi` links `crates/gesture` with its `serde` feature. The
  gesture and recogniser crates are unchanged, and stay wasm-clean.
- Hosts get the same report as Rust callers, including every abstention.
  The report stays a disposable local result, as ADR 0014 requires.
