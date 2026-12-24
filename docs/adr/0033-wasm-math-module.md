# 0033 · WebAssembly maths module

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-18
- Task: [M8.10 · #143](https://github.com/InkCommons/inkcommons-recognition/issues/143)
- Renumbered from 0027 on 2026-12-18 to resolve a duplicate number

## Context

The M8.9 recogniser turns the strokes of one maths region into a
[maths result v1](0023-math-result-v1.md). Editors need it in browsers
and workers, next to the [line package](0010-wasm-package.md). Most notes
have no formula. A formula is either selected by the writer or proposed by
the [page analysis](0013-page-analysis.md), which today finds stacked
fractions only.

## Decision

Ship the maths recogniser as a separate, optional module: `math.wasm` and
`math.mjs` with TypeScript declarations, built by `scripts/build-wasm.sh`
next to the line package. It reuses the line package's ABI: an
import-free Rust cdylib, a Rust-owned input buffer, UTF-8 JSON requests
and replies, and errors as a separate status.

- The host passes four files as bytes: the pair model, its alphabet, the
  context model and its alphabet. It may give a model ID and version, which
  are written to every result.
- `recognize(strokes, { maxCandidates })` reads all given strokes, in
  writing order, as one region. Stroke indices in the result are those of
  the request.
- `recognizePage(strokes, { maxCandidates, ruling })` runs the page
  analysis and reads each maths region it reports. Each region is returned
  as a maths InkML annotation region: page stroke ordinals, no truth, and
  a result in region stroke indices. The host can store it as is.
- `maxCandidates` is 1 to 16 and defaults to 5, as in the line package.
- Every result is checked against the maths result v1 contract for its
  region's ink before it leaves Rust.

The line package does not link the maths code, and its API and size do not
change.

Alternatives considered:

- *Maths functions inside `recognizer.wasm`.* One file to deploy, but every
  text-only host would download about 230 KB more gzipped and load a model
  it never uses.
- *Remapping results to page ordinals.* It would make the result valid for
  the page ink rather than its region. That breaks the rule of the maths
  annotation, where results use region-local indices.

## Consequences

- Hosts that offer maths load two modules, each with its own memory.
- A CI smoke test compares the module with native Rust on a seeded model.
  The [budget report](../../eval/reports/m8.10-math-wasm-budget.md) measures
  the trained models.
- Page analysis proposes stacked fractions, not whole formulas, so
  `recognizePage` reads only those parts of a line. Until page analysis
  finds whole formulas, editors should read a writer's selection with
  `recognize`.
