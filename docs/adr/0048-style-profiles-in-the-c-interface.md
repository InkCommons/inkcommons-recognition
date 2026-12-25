# 0048 · Style profiles in the C interface

- Status: proposed
- Date: 2026-12-25
- Task: [#363](https://github.com/InkCommons/inkcommons-recognition/issues/363)

## Context

Native hosts such as InkCommons.jl reach recognition, synthesis and
gesture comparison through the C interface
([ADR 0045](0045-native-c-interface.md),
[ADR 0046](0046-synthesis-in-the-c-interface.md),
[ADR 0047](0047-gesture-comparison-in-the-c-interface.md)). They also need
the style profiles of `crates/graphometry`
([ADR 0043](0043-graphometry.md)): one writer's profile measured from
lines aligned to their texts, a population pooled from several writers,
the comparison of one writer with a population, and synthesis in a
profile's style. The pooling code lived in `crates/inbox`, which is a host
application. The measures, the alignment and the cursive fit are still
being refined, so the interface must not freeze their shape.

## Decision

- Move `population.rs` from `crates/inbox` into `crates/graphometry`. The
  inbox re-exports it as `inkcommons_inbox::population`, so its callers
  are unchanged.
- Add `inkcommons_style_profile` to `crates/capi`: request
  `{version, samples, created, seed, bootstrap, files}`, each sample
  `{ink, text, language}`. Each line goes through `align::align` with the
  engine's text model and default thresholds, then the lines go through
  `profile::build` as training samples. The reply is
  `{version, profile, alignment}`, the profile unchanged.
- Add `inkcommons_style_population`: request
  `{version, profiles, created, compare}`. The reply is
  `{version, population, writers, export, comparisons}` from
  `population::pool`, `compare` and `export`. The per-writer values used
  for comparison never leave the call.
- `inkcommons_synthesize` takes exactly one of `hand` and `profile`. A
  profile is written through `engine::fit`; its line spacing is used when
  the request has none.
- Profiles cross the interface as JSON values and are not re-modelled in
  `crates/capi`: fixes to the measures, the alignment or the fit reach
  hosts without interface changes. Both functions are added to ABI
  version 1 as before: hosts look the symbols up.
- `examples/style.rs` of `crates/capi` calls `crates/graphometry`
  directly. It is the native reference of host parity tests.

## Consequences

- `crates/capi` links `crates/graphometry`, which stays wasm-clean.
- The privacy rules of ADR 0043 stay with the profile: an individual
  profile is personal data and a population is publishable from 5
  writers only. Hosts store profiles locally; the interface does no I/O.
