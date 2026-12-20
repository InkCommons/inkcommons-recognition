# 0039 · Maths vocabulary v2: vectors and the editor's keyboard

- Status: accepted (2026-12-20, maintainer decision)
- Date: 2026-12-19 (proposed), 2026-12-20 (accepted)
- Task: M8.12 (vocabulary v2), from the
  [maths symbol coverage audit](../maths-symbol-coverage.md)

## Context

[Vocabulary v1](../spec/math-vocabulary.md) has 118 symbols and the six
CROHME relations. It follows the initial scope of
[ADR 0022](0022-mathematical-expressions-scope.md), which leaves accents,
vector arrows, matrices and environments out.

The formula editor's on-screen maths keyboard offers much more, and so does
French school mathematics: vectors, sets, logic, double arrows, ∂, ∬, and
the rest of the Greek alphabet. The [audit](../maths-symbol-coverage.md)
finds that vectors are missing from every layer except the editor:

- vocabulary, synthetic grammar and LaTeX prior;
- cursive engine;
- capture lists.

The other keyboard symbols are missing from the model side too. Today, a
formula containing any of them is rejected whole.

Adding output classes changes the model's output layer. It needs a new
training and cannot enter a run whose rules are already registered, such as
M8.11e.

## Decision

### 1. A vocabulary v2, a superset of v1

The order and spellings of v1 are kept, so a v1 label graph is a valid v2
graph. A model of one version declares that version in its result.

The new classes are appended, 55 in all, 173 in total:

| Group | New symbols |
| --- | --- |
| Vectors | `\overrightarrow`, `\overleftarrow`, `\lVert`, `\rVert`, `\wedge`, `\perp`, `\imath`, `\jmath`, `;` |
| Logic and arrows | `\Rightarrow \Leftarrow \Leftrightarrow \leftarrow \leftrightarrow \exists \nexists \forall \neg` |
| Sets | `\in \notin \ni \not\ni \cup \cap \subset \subseteq \complement` |
| Decorations | `\overline`, `\underline` |
| Calculus | `\partial`, `\iint` |
| Functions | `\arcsin \arccos \arctan` |
| Punctuation | `:` |
| Greek | `\zeta \eta \iota \kappa \nu \xi \upsilon \chi \psi \vartheta \varpi \varrho \varsigma \Gamma \Theta \Lambda \Xi \Upsilon \Phi \Psi` |

Some symbols are one symbol whose ink has several strokes, as `\neq` is in
v1: `\notin`, `\nexists` and `\not\ni`.

### 2. Decorations over a group use `Below`, with no new relation

An over-arrow, an overline or an underline is one graph symbol. It is
linked to the first symbol of the row it decorates:

- `\overrightarrow`, `\overleftarrow` and `\overline` link by `Below`;
- `\underline` links by `Above`.

A fraction bar already links to its denominator the same way. The six
CROHME relations are enough, and existing label-graph tools keep working.

Validity rules:

- a decoration has exactly one of `Below` or `Above` as listed, and no
  `Inside`;
- it may carry `Sub` and `Sup`, which attach to the decorated group
  (`\vec{e}_x`, `\lVert\vec{u}\rVert^2` on `\rVert`);
- `-` keeps its v1 rule (both `Above` and `Below`), so a lone bar over a
  group is `\overline`, not a fraction.

### 3. One arrow in ink, two spellings in LaTeX

The ink of a short arrow over one letter and of a long arrow over a group
is the same gesture: only its length differs. So there is one label,
`\overrightarrow`. Canonical LaTeX writes:

- `\vec { u }` when the argument is one symbol;
- `\overrightarrow { A B }` otherwise.

As input, `\vec{AB}` normalises to `\overrightarrow { A B }` and
`\overrightarrow{u}` to `\vec { u }`.

### 4. Input-only spellings

These are read on input but never written:

| Input | Canonical |
| --- | --- |
| `\mathbf{u}`, `\boldsymbol{u}`, `\vec{\mathbf{u}}` | `\vec { u }` |
| `\|`, `\Vert`, `\left\Vert … \right\Vert`, `‖` | `\lVert … \rVert` |
| `\vec{i}`, `\vec{j}` | `\vec { \imath }`, `\vec { \jmath }` |
| `\lnot`, `\owns`, `\not\owns`, `\larr`, `\lArr`, `\lrArr`, `\colon` | `\neg`, `\ni`, `\not\ni`, `\leftarrow`, `\Leftarrow`, `\leftrightarrow`, `:` |
| `^{\prime}`, `^{\prime\prime}`, `^{\doubleprime}` | primes as ordinary symbols, `f '`, as handwriting is read |

Bold has no handwritten form. A bold letter that is not a vector would be
misread, and the canonical form records no style.

The prime rule changes a canonical form of v1: `f^\prime` gives `f '` in
v2 instead of `f ^ { ' }`. References of earlier lists must be normalised
under the version they were written for.

### 5. Out of v2

These are left for later, each with its own ADR:

- **Column vectors and matrices** (`pmatrix`). They need a multi-row
  layout node in the tree, the graph, LaTeX, MathML and the cursive engine.
  Until then, coordinates are written on one line, `( x ; y )`.
- Bold on output, and the semantics of vectors (M8.13).
- `\varkappa`, `\varUpsilon` and the editor's Ɛ (a Latin letter).
- `*`.
- Separate classes for `\varepsilon` and `\varphi`. They have one
  handwritten form each and stay aliases.

### 6. Order of work

1. The cursive engine draws the new symbols and the decorations, with their
   stroke orders. The synthetic ink comes from the engine.
2. Spec v2, canonicaliser and label-graph rules, MathML.
3. Grammar `inksynth-math-2` with the vector templates of the audit, and a
   rebuilt LaTeX prior.
4. Held-out lists. The draft vector list `math-vec-v1` (10 dev and 20 test
   prompts) becomes a checked list. A test proves that the grammar never
   writes any of its formulas.
5. Training (M8.12): selection on the dev splits, the test splits read once.

## Consequences

- The site, the inbox and the evaluation tools accept every symbol of the
  editor's keyboard. The model reads them only after M8.12.
- The output layer grows from 118 to 173 classes. Results declare their
  vocabulary version, and v1 results stay valid v2 results.
- The decoration rule keeps the label-graph format and its CROHME
  relations, so label-graph metrics need no change.
- Accepting the proposal changes nothing by itself. Each step above is its
  own PR.

## Implementation notes

Recorded when step 2 was implemented ([spec v2](../spec/math-vocabulary.md#vocabulary-v2)):

- The grammar of step 3 is `inksynth-math-3`: the name `inksynth-math-2`
  was taken by M8.11e, whose corpora must stay reproducible.
- `\lrArr` is the double arrow ⇔ in the input tools that define it, so it
  reads as `\Leftrightarrow`; the single arrow's spelling is `\lrarr`. The
  table in section 4 pairs `\lrArr` with `\leftrightarrow`; the reader
  follows the tools' meaning. The maintainer may reverse this.
- Unlisted but unambiguous input spellings are also read: `\implies`,
  `\impliedby`, `\iff`, `\gets`, `\land`, `\not\in`, `\not\exists`,
  `\not=`, and the Unicode characters of the new symbols.
