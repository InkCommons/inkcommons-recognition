# 0034 · Whole-formula maths regions in page analysis

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-18
- Task: M5.2 follow-up, [#145](https://github.com/InkCommons/inkcommons-recognition/issues/145)
- Amends: [ADR 0013](0013-page-analysis.md), "stacked fractions as the only
  non-text detectors"

## Context

[ADR 0013](0013-page-analysis.md) proposed stacked fractions as the only
maths regions. The [maths module](0033-wasm-math-module.md) reads each
region of `recognizePage`, so it read the fraction alone and never a whole
formula. M8 needs the maths model to run in a browser on page regions.

## Decision

Page analysis proposes whole formula rows, deterministically, in the
recogniser crate (no model, no threads, WebAssembly).

1. **Seeds** are signs that prose rarely has: stacked fractions (as
   before), relations written as two consecutive strokes of similar width
   one above the other (`=`, `\approx`, `\leq`, `\geq`), `+` as two
   crossing straight strokes, and `<` or `>` as one stroke with two
   straight arms. Bars that belong to a capital (a third bar, or a stem
   ending at a bar, as in `E` and `F`) and the arm of `k` are not seeds.
2. **Row core.** Each seed grows from member to member along its row:
   symbols whose vertical centre is close (in proportion to their size) and
   whose horizontal gap is at most two page heights. Two seeds on one row
   share a region. Long cursive words never join.
3. **Limits.** A small seeded row (at most four symbols) stacked under or
   over a large operator or a function name such as `lim` joins its row.
4. **Scripts and marks.** Every other symbol joins the closest core member
   within reach: beside it on its row, as a script of a taller base, or
   stacked on a large operator, function name or fraction. Distances use
   the symbol size of the row. A second pass lets scripts of several
   symbols reach each other.

Region strokes leave text lines. The layout keeps its partition: every
ordinal is in one line, drawing, maths region or the unresolved list.
`PageLayout`, the WebAssembly ABI and the result contracts do not change.

Evaluation uses synthetic maths, mixed and prose pages from `inksynth
math` with `text_lines`, scored by `inkrec math-regions` against
thresholds committed before scoring
([report](../../eval/reports/m5.2-math-regions.md)).

## Consequences

- On synthetic pages, most formulas are proposed as one region and the
  maths module reads them end to end. Formulas without a seed, such as
  `A ( 2 , - 1 )`, stay text.
- Inline maths in prose is not tested: a seed in a prose line takes the
  symbols around it but not the long words. Lines of separate capitals,
  such as `KITCHEN-STUFF`, can be taken as maths.
- The rules are tuned on synthetic validation ink from one hand. Real
  handwriting, other scripts and dense layouts need their own evaluation,
  and may need the maths model scores to decide between text and maths.
- Analysis stays below a millisecond per page natively on synthetic pages.
