# 0046 · Synthesis in the C interface

- Status: proposed
- Date: 2026-12-25
- Task: [#359](https://github.com/InkCommons/inkcommons-recognition/issues/359)

## Context

The C interface of [ADR 0045](0045-native-c-interface.md) serves native
hosts such as InkCommons.jl. That package also writes synthetic ink with
the hands of the Cursive engine, with per-letter truth spans, for any text
length. The engine lays out at most 128 characters per call; the style
preview of `crates/inbox` (#340) already wraps longer texts into lines.

Two other routes were considered. The Cursive repository has its own C
functions, but they need a second native library per platform and give
one line of points, without wrapping. Reimplementing the hands in Julia
would duplicate the engine and drift from it.

## Decision

- Add `inkcommons_synthesize` to `crates/capi`. The request is
  `{version, text, hand, seed, language, lineWidth, lineSpacing}`, with the
  hand by its engine name. The reply is `{version, inkml, lines}`.
- Wrap and stack as the style preview does: newlines kept, word wrapping to
  `lineWidth` (60, at most 128), longer words cut, seed `seed + i` for line
  `i`, a pitch of `lineSpacing` (4) x-heights measured on the first line, a
  600 ms pause between lines.
- Export the whole page once with the engine's `export_inkml`, after
  shifting the letter indices of each line into the joined truth (lines
  joined by `\n`). The document is InkCommons InkML profile v1; one line is
  byte for byte the engine's own export.
- The function needs no engine handle or model file. It is added to ABI
  version 1: adding a function does not change the existing ones, so hosts
  look the new symbol up and report an older library instead of failing
  at load. Changing or removing a function still bumps the version.
- `examples/synthesize.rs` prints the same document from the command line
  as the native reference for host parity tests.
- Style profiles (graphometry, ADR 0043) can later take the place of `hand`
  in the same request, through `inkcommons_graphometry::engine`.

## Consequences

- One native library serves recognition and synthesis on every platform.
- The library now links the Cursive engine at the workspace pin; a new pin
  changes synthetic ink, and hosts regenerate their parity fixtures.
