# 0024 · Delayed-mark reordering before recognition

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-18
- Task: M2.6

## Context

French school practice is to finish a word before adding its accents, i
dots and t bars. The synthetic training ink mostly writes each mark right
after its letter. The research preview reads an École-hand « établi » in
school order as « etabli » (0.53) ahead of « établi » (0.24). Moving the
marks next to their letters by hand gives « établi » 0.93.

[ADR 0007](0007-line-features-v1.md) defines features in the original
writing order. [ADR 0016](0016-ctc-forced-alignment.md) defines spans on
the original strokes. Neither contract may change for this.

## Decision

1. Add a deterministic delayed-mark step to the Rust recogniser, specified in
   [delayed marks v1](../spec/delayed-marks.md). It returns a writing order
   made of point ranges of the original strokes and never edits the ink.
2. Recognition reads the reordered copy and maps every span and forced
   alignment back to the original stroke and point indices. Result v1, the
   InkML profile and feature v1 are unchanged.
3. `Options::mark_order` and the WebAssembly option `markOrder` select
   `off`, `strokes` or `split`. **`strokes` is the default** in the
   recogniser, incremental sessions, writer adaptation and WebAssembly.
   `split` is experimental.
4. `inkrec batch` keeps `off` unless `--mark-order` is given, so frozen
   evaluation protocols and the Julia/Rust greedy parity check reproduce
   byte for byte.
5. The C interface exposes the same step as `inkcommons_mark_order`, and
   Julia wraps it as `mark_order` and `reorder_ink`, so training can use
   the same code later.

## Consequences

- With the current checkpoint, `strokes` leaves every native synthetic test
  line unchanged and cuts strict French CER on school-order lines from
  7.30% to 2.95%. Real English PluColl ink moved by two character edits in
  1,792 to 2,232 characters. See the [M2.6 report](../../eval/reports/m2.6-delayed-marks.md).
- A whole-word body followed by all its marks (Eduscol-2013-b) is not helped
  by `strokes`. `split` helps that case but hurts the validation hand.
- Hosts that use the recogniser through `inkcommons-core` get the new
  default without any change. A host that needs the writing order passes
  `markOrder: 'off'`.
- A model retrained on reordered ink must record its mark order with the
  weights. The model format does not hold it yet. Add a metadata field in a
  later ADR before publishing such a model.
