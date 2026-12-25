# 0052 · Systems of equations: a maths system result

- Status: accepted (2026-12-25, maintainer decision)
- Date: 2026-12-25
- Task: maths systems of equations, a follow-up of inkcommons.github.io
  PR #168

## Context

[ADR 0022](0022-mathematical-expressions-scope.md) and the
[vocabulary](../spec/math-vocabulary.md) leave systems and `cases` out of
the first maths scope. [ADR 0039](0039-math-vocabulary-v2.md) leaves
matrices out too: a multi-row layout node would change the tree, the
label graph, LaTeX, MathML and the cursive engine.

Writers still write systems: a tall left brace and two or three
equations. Read as one region, `{ 2x − y = 1 ; x + y = 2 }` becomes
`2 x ^ { | x + y = 2 } - y = 1` in `inkrec math-read`, the C interface,
the classic site reader, inkinbox and the Obsidian plugin.

The site's Formula preview has read such systems since PR #168, in
JavaScript (`recognition/demo/system-rows.mjs`): it finds the brace by
its shape and position, groups the rows, reads each row as one region and
keeps only complete equations. That logic is not in the library, so no
other host has it, and it cannot be tested with the Rust page layer.

## Decision

1. **The reader is in Rust,** in the page layer
   (`crates/recognizer/src/page/system.rs`), as a port of the site's
   reader with its tests. It needs no new model, class or feature: rows
   are read by the existing region reader, so every build reads them as
   it reads any formula. It is the one reference behaviour; the site
   calls it through the WebAssembly maths module.
2. **A separate contract,** the [maths system result v1](../spec/math-system.md),
   `"kind": "math-system"`, as [ADR 0023](0023-math-result-v1.md) did for
   maths beside text. It holds the brace's stroke index and one row per
   equation: the row's input strokes and a maths result v1 with exactly
   one candidate, in row-local stroke indices. A projection gives
   `\begin{cases} … \\ … \end{cases}` and a MathML Core table. Maths
   result v1, the vocabulary and the label graph are unchanged.
3. **Opt in.** `inkrec math-read --systems`, `"systems": true` in a C
   interface maths request and in the WebAssembly `recognize` request.
   Without it, or when no system is found, the reply is the usual maths
   result. A host that reads `kind` sees which one it got.
4. **No meaning.** The brace is not a symbol of any row, no relation
   links the rows, and the result says nothing about the solutions.

Two changes from the site's first version, found on synthetic ink:

- a cusp brace's arms must bow towards their stems, so a straight angle
  bracket is no brace (33 of 300 synthetic negatives were read as
  systems before);
- when the page reader puts the brace inside one of two regions, or
  leaves ink other than the brace unresolved (a minus sign split off at
  a wide operator), the rows are split geometrically, as when it splits
  a row (24 of 240 synthetic systems were lost before, all two-row
  systems in two hands; with the site's formula engine, the two-row
  systems of one hand of ten).

Alternatives considered:

- *A multi-row node in the label graph.* It is the general answer for
  matrices too, but it changes maths result v1, the vocabulary, the
  validators, the metrics and the cursive engine, and it would need new
  training data. A system of complete equations does not need it.
- *`\begin{cases}` in the `latex` of a maths result v1.* The validator
  recomputes LaTeX and MathML from the graph and would reject it.
- *Keep the reader in the site and test the Rust port against it.* Two
  implementations would drift.
- *Always on.* It would change replies for existing hosts.

## Consequences

- New: `schema/math-system.v1.json`, an example and the spec. Hosts that
  want systems pass the option and handle both kinds.
- The site can drop `system-rows.mjs` once it ships a maths module built
  with this reader.
- Each row costs one region reading; a page reading is added for two
  rows. Ink without a tall left stroke returns at once.
- Systems in the InkML `inkcommons-math` annotation, metrics on real
  systems, matrices and column vectors stay open.
- inkinbox and the Obsidian plugin need a release with the option to
  benefit.
