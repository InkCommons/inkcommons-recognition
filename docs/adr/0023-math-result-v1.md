# 0023 · Maths result v1

- Status: accepted
- Date: 2026-12-18 (accepted by the maintainer)
- Task: [M8.2 · #104](https://github.com/InkCommons/inkcommons-recognition/issues/104)

## Context

[ADR 0022](0022-mathematical-expressions-scope.md) brings handwritten
formulas into scope and requires a result that keeps every symbol linked to
its strokes. It also requires LaTeX and MathML, several scored hypotheses,
correction one symbol at a time, and no shared contract change outside an
ADR.

[Result v1](0003-recognition-result-v1.md) and
[result v2](0020-recognition-result-v2.md) describe a text: a string with
character offsets. A formula is a tree of symbols. Its LaTeX is a
projection that loses the stroke links. [InkML profile v1](0006-inkml-profile-v1.md)
stores one whole-document text reading and cannot hold several regions.

The [maths vocabulary v1](../spec/math-vocabulary.md) (M8.3) already fixes
symbol labels, relations, valid label graphs and canonical LaTeX.

## Decision

Propose the [maths result v1](../spec/math-result.md), a separate contract
with `"kind": "math"`:

1. **Label graph first.** Each candidate lists symbols with label, score,
   ink ranges and alternatives, and the relations of a valid label graph in
   canonical order. The ink range object and the score, snapshot and model
   rules are those of result v1, so editors reuse their code.
2. **Projections included and checkable.** Each candidate also carries its
   canonical LaTeX and its Presentation MathML. Both are fully determined by
   the graph, so a validator can recompute them. Editors without the Rust
   code can render and copy at once.
3. **MathML Core with symbol links.** The MathML uses MathML Core elements
   only, one element per symbol, and a `data-symbol` attribute that links
   the rendered formula back to the symbol and its strokes.
4. **Per-symbol alternatives** support correcting one symbol without a new
   recognition.
5. **Ink first, visibly.** Ink that no symbol explains goes in
   `unassigned`. A final snapshot accounts for every input point. No point
   belongs to two symbols of one candidate.
6. **Regions in InkML.** A new top-level annotation, `inkcommons-math`,
   lists maths regions by trace ordinals, with an optional reference graph
   (`truth`) and an optional final result. Profile v1 is unchanged.
7. **No meaning in this contract.** A semantic reading (Content MathML with
   OpenMath symbols, MathJSON) is a separate document (M8.13).

Alternatives considered:

- *A maths candidate inside result v2.* It would make every text consumer
  handle a graph and change a contract that `inkcommons-core` already
  implements. A separate kind keeps text readers untouched.
- *LaTeX only.* It is small, but it loses the stroke links and per-symbol
  correction, against the ink-first rule.
- *Graph only, projections computed by the editor.* It would oblige every
  consumer to reimplement canonical LaTeX and MathML. Duplicating them in
  the result costs a few hundred bytes per candidate.
- *An optional semantic field.* Meaning can be ambiguous or absent for a
  correct layout. Mixing it in would make a valid result depend on an
  interpretation.
- *Profile v2 with regions.* It would force a version bump on text-only
  readers for a feature they do not use.

## Consequences

- After acceptance, phase 2 adds the JSON schema, examples, Rust and Julia
  types, the MathML writer in `crates/math` and validation against the
  input ink. M8.4 metrics, M8.5b corpora and M8.9 output then depend on it.
- `inkcommons-core` needs a follow-up issue: read and write the
  `inkcommons-math` annotation, call a region recogniser, render `mathml`,
  map `data-symbol` to strokes, and offer alternatives.
- Results carry several projections of one graph. A validator rejects a
  result whose LaTeX or MathML disagrees with its graph, so producers must
  use the reference writers.
- Changing the MathML mapping is a contract change. A new vocabulary
  version is not, but readers reject vocabularies they do not know.
- Symbols may share a stroke through disjoint point ranges in results,
  while reference graphs assign whole strokes. Metrics (M8.4) must state
  how they score partial strokes.
