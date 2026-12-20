# Maths vocabulary, LaTeX subset and label graphs v1 and v2

- Task: [M8.3 · #102](https://github.com/InkCommons/inkcommons-recognition/issues/102)
- Decision: [ADR 0022](../adr/0022-mathematical-expressions-scope.md),
  v2: [ADR 0039](../adr/0039-math-vocabulary-v2.md)
- Implementation: [`crates/math`](../../crates/math) (`inkcommons-math`)

These formats are internal to InkCommons maths work. Formula generation
(M8.5a in `inkcommons-cursive`, M8.5b in `crates/synth`), metrics (M8.4) and
the recogniser (M8.9) share them. They are **not** the result contract
shared with `inkcommons-core`, which is task M8.2. A change that removes or
renames a symbol, a relation or a canonical spelling needs a new version.

Three levels describe a formula:

1. **LaTeX**, in the subset below, as input and as a canonical text form;
2. a **layout tree**: rows of symbols, fractions and roots, with scripts;
3. a **symbol label graph**: symbols with their stroke ordinals, and
   relations between symbols. This is the reference, because it is the only
   level that keeps the link to the ink.

The layout tree and the label graph convert into each other without loss.
LaTeX is a projection of both.

## Symbols

Each symbol has a canonical LaTeX token, which is also its label in label
graphs, and a Unicode text for display. The order is fixed within v1.

| Class | Count | Labels |
| --- | --- | --- |
| Digit | 10 | `0` to `9` |
| Latin | 52 | `a` to `z`, `A` to `Z` |
| Greek | 18 | `\alpha \beta \gamma \delta \epsilon \theta \lambda \mu \pi \rho \sigma \tau \phi \omega \Delta \Sigma \Pi \Omega` |
| Operator | 9 | `+ - \pm \times \div \cdot / ! '` |
| Relation | 8 | `= \neq < > \leq \geq \approx \to` |
| Delimiter | 7 | `( ) [ ] \{ \} \|` |
| Large operator | 6 | `\sqrt \sum \prod \int \lim \infty` |
| Function | 6 | `\sin \cos \tan \log \ln \exp` |
| Punctuation | 2 | `, .` |

118 symbols in total. Notes:

- `-` is both the minus sign and the **fraction bar**. Ink cannot tell them
  apart alone; relations do (see below).
- `'` is the prime. It is an ordinary symbol to the right of its base, even
  though LaTeX treats `f'` as a superscript.
- Function names and `\lim` are **single symbols**. Written in cursive, a
  name is often one stroke, and a stroke belongs to one symbol.
- `\Sigma` and `\Pi` (letters) differ from `\sum` and `\prod` (operators
  with limits). The recogniser decides from size and context.
- `\epsilon` is drawn in either common form. Handwriting does not
  distinguish it from `\varepsilon`, which is an input alias.

## Relations

| Relation | Meaning |
| --- | --- |
| `Right` | Next symbol on the same baseline |
| `Sup` | Superscript, or upper limit of `\int` |
| `Sub` | Subscript, or lower limit of `\int` |
| `Above` | Numerator of a fraction bar, upper limit of `\sum \prod \lim`, index of `\sqrt` |
| `Below` | Denominator of a fraction bar, lower limit of `\sum \prod \lim` |
| `Inside` | Radicand of `\sqrt` |

These are the six relations of CROHME label graphs. Their names in `.lg`
files are the ones in the table.

## LaTeX subset

Input is read as a sequence of tokens. White space is ignored.

```text
formula   = row
row       = { item }                       (at least one node)
item      = atom | group | sizer | script | ignored
group     = "{" row "}"                    (spliced into the enclosing row)
atom      = symbol | fraction | root
fraction  = ("\frac" | "\dfrac" | "\tfrac") argument argument
root      = ("\sqrt" | "√") [ "[" row "]" ] argument
argument  = "{" row "}" | atom
script    = ("^" | "_") argument          (attaches to the previous node)
sizer     = ("\left" | "\right") (delimiter | ".")
ignored   = "\," | "\:" | "\;" | "\!" | "\ " | "~" | "\quad" | "\qquad"
          | "\displaystyle" | "\textstyle" | "\limits" | "\nolimits"
```

A `symbol` is a canonical token from the table, an alias, or a Unicode
character:

| Input | Canonical |
| --- | --- |
| `\le`, `≤` | `\leq` |
| `\ge`, `≥` | `\geq` |
| `\ne`, `≠` | `\neq` |
| `\lt`, `\gt` | `<`, `>` |
| `\rightarrow`, `→` | `\to` |
| `\lbrace`, `\rbrace` | `\{`, `\}` |
| `\vert`, `\mid` | `\|` |
| `\prime`, `′` | `'` |
| `\doubleprime`, `″` | `{ ' ' }`, so `f^\doubleprime` is `f ^ { ' ' }` |
| `\varepsilon`, `\varphi` | `\epsilon`, `\phi` |
| `−` (U+2212), en dash (U+2013) | `-` |
| `± × ÷ · ⋅ ≈ ∞ ∑ ∏ ∫` | `\pm \times \div \cdot \cdot \approx \infty \sum \prod \int` |
| Greek letters of the table, as characters | their command |
| `\lvert`, `\rvert` | `\|` |
| `\longrightarrow` | `\to` |
| `\leqslant`, `\geqslant` | `\leq`, `\geq` |
| `\cdotp`, `\centerdot` | `\cdot` |
| `\exponentialE`, `\imaginaryI`, `\differentialD` | `e`, `i`, `d` |
| `\Alpha \Beta \Epsilon \Zeta \Eta \Iota \Kappa \Mu \Nu \Omicron \Rho \Tau \Chi` and the characters `Α Β Ε Ζ Η Ι Κ Μ Ν Ο Ρ Τ Χ` | the Latin capital drawn the same: `A B E Z H I K M N O P T X` |
| `\omicron`, `ο` | `o` |
| `\char"0391`, `\char913` | the character with that code point, then as above |
| `\operatorname{sin}`, `\mathrm{ln}`, `\mathit{exp}` | the function symbol `\sin`, `\ln`, `\exp` (also `\lim`) |
| `\mathrm{d}`, `\mathit x`, `\mathrm{\Delta}` | the content, read as usual: `d`, `x`, `\Delta` |

Greek capitals that look like Latin ones are not separate symbols: ink
cannot tell them apart, so they read as Latin capitals. The formula editor's
on-screen maths keyboard writes them as `\char"0391` and so on, and its
differential d as `\mathrm{d}`. `\mathrm`, `\mathit` and `\operatorname`
around any other word, `\mathrm{abs}` or `\operatorname{arcsin}`, are
rejected rather than read as separate letters.

Rules:

- A script attaches to the previous symbol or root in the same row. Each
  node has at most one superscript and one subscript. Scripts on a fraction
  are rejected: wrap the fraction in delimiters.
- Groups are spliced, so `{x}^2` is `x^2`. Rows and groups are never empty.
- `\left` and `\right` only mark delimiters; the size is not kept.
  `\left.` and `\right.` produce nothing.
- In a root index, `]` ends the index unless it is braced: `\sqrt[{]}]{x}`.
- Nesting deeper than 32 levels is rejected.
- Rejected with an error and a byte offset: unknown commands and
  characters, `&`, `\\`, environments (`\begin`, `\end`), unbalanced
  braces, missing arguments, scripts without a base, duplicate scripts.

Matrices, systems, `cases`, accents, vector arrows, `\text` and other
constructs outside the [initial scope](../adr/0022-mathematical-expressions-scope.md#1-scope)
are rejected by v1. v2 reads vector arrows, `\overline` and `\underline`
([below](#vocabulary-v2)). They are not dropped silently.

## Canonical LaTeX

Every layout has exactly one canonical spelling:

- tokens separated by one space;
- canonical tokens only, no aliases, no sizers, no spacing commands;
- every argument braced: `\frac { a } { b }`, `\sqrt [ 3 ] { x }`,
  `x ^ { 2 }`;
- subscript before superscript: `x _ { i } ^ { 2 }`.

Examples:

| Input | Canonical |
| --- | --- |
| `x^2+1` | `x ^ { 2 } + 1` |
| `\dfrac12` | `\frac { 1 } { 2 }` |
| `\left( \frac{a}{b} \right)` | `( \frac { a } { b } )` |
| `\sum\limits_{i=1}^n` | `\sum _ { i = 1 } ^ { n }` |
| `α ≤ π` | `\alpha \leq \pi` |

Canonical LaTeX is valid LaTeX and normalising it again returns the same
string. Comparing canonical strings compares layouts, and token edit
distances can count on single-space separation.

## From layout to label graph

Each symbol, fraction bar and root sign becomes one graph symbol. Relations
are added as follows:

| Layout | Relations |
| --- | --- |
| Row `a b` | `a Right b`, from the head of each node to the head of the next |
| `x ^ { 2 }`, `x _ { i }` | `x Sup 2`, `x Sub i` |
| `\sum`, `\prod`, `\lim` with `_` and `^` | `Below` and `Above` |
| `\int` with `_` and `^` | `Sub` and `Sup` |
| `\frac { a } { b }` | bar `-` with `Above a` and `Below b` |
| `\sqrt [ n ] { x }` | `\sqrt` with `Above n` and `Inside x` |

The head of a fraction is its bar, the head of a root its sign. A relation
points to the first symbol of the child row. `Right` from a base skips its
scripts, so in `x ^ { 2 } + 1` the edges are `x Sup 2`, `x Right +` and
`+ Right 1`.

Symbols are numbered in reading order: each node, then its index or
numerator, then its radicand or denominator, then its subscript and
superscript.

## Valid label graphs

A label graph is valid when:

- it has at least one symbol;
- each edge refers to two different existing symbols;
- each symbol has at most one parent and at most one child per relation;
- exactly one symbol has no parent (the root) and every symbol is
  reachable from it, so the relations form a tree;
- a `-` with `Above` or `Below` has both, and no `Sup`, `Sub` or `Inside`;
- a `\sqrt` has `Inside`, and no `Below`;
- other symbols have no `Inside`. Only `\sum`, `\prod`, `\lim` and `\int`
  may have `Above` or `Below`;
- a symbol does not have both `Sup` and `Above`, or both `Sub` and `Below`;
- either every symbol has strokes or none does (a layout-only graph), and
  no stroke belongs to two symbols;
- nesting is at most 32 levels.

Handwriting does not always follow print conventions. A valid graph may
place the limits of `\sum` at the corners (`Sup`, `Sub`) or those of `\int`
above and below. Both map to the same layout tree, and normalising the graph
rewrites them in the canonical placement and order while keeping each
symbol's strokes.

Strokes are ordinals of the physical traces in document order, as in
[InkML profile v1](inkml-profile.md). Label graphs assign whole strokes.
Engine-generated ink therefore lifts the pen between symbols.

## `.lg` files

Label graphs are stored as object-relation text files, the format of
CROHME tools and `lgeval`:

```text
# InkCommons maths label graph, vocabulary v1
O, s0, x, 1.0, 0
O, s1, 2, 1.0, 1
O, s2, +, 1.0, 2, 3
O, s3, 1, 1.0, 4
R, s0, s1, Sup, 1.0
R, s0, s2, Right, 1.0
R, s2, s3, Right, 1.0
```

- `O, id, label, weight, strokes…` declares a symbol. The label is the
  canonical token, except the comma, which is `COMMA`.
- `R, parent, child, relation, weight` declares a relation. `EO` is read
  as a synonym.
- Lines starting with `#` and empty lines are ignored. Fields are trimmed.
- The reader accepts any identifiers and weights and keeps the order of `O`
  lines. The writer names symbols `s0`, `s1` and so on, and writes weight
  `1.0`.

Using this format does not imply using CROHME data. Both CROHME and
MathWriting are rejected in [`data/datasets.toml`](../../data/datasets.toml).

## Vocabulary v2

Vocabulary v2 (`inkcommons-math/2`, [ADR 0039](../adr/0039-math-vocabulary-v2.md),
task M8.12) is the current version. It is a superset of v1: the 118 symbols
above keep their order and spellings, and 64 symbols follow them, 182 in
all: 55 from the start, then 9 by [amendment 1](../adr/0039-math-vocabulary-v2.md#amendment-1)
(2026-12-20, before any v2 model), at indices 173 to 181. A v1 label graph is a valid v2 graph. A model declares the version of
its output layer in its result (`vocabulary`); a v1 result is also a valid
v2 result.

| Class | Count | Labels |
| --- | --- | --- |
| Decoration | 4 | `\overrightarrow \overleftarrow \overline \underline` |
| Delimiter | 2 | `\lVert \rVert` (norm bars) |
| Operator | 6 | `\wedge \cup \cap \complement \partial`, `*` (amendment 1) |
| Relation | 12 | `\perp \Rightarrow \Leftarrow \Leftrightarrow \leftarrow \leftrightarrow \in \notin \ni \not\ni \subset \subseteq` |
| Logic | 4 | `\exists \nexists \forall \neg` |
| Latin | 3 | `\imath \jmath` (dotless, for unit vectors), `\ell` (ℓ, amendment 1) |
| Set | 6 | `\mathbb{N} \mathbb{Z} \mathbb{D} \mathbb{Q} \mathbb{R} \mathbb{C}` (ℕ ℤ 𝔻 ℚ ℝ ℂ, amendment 1) |
| Large operator | 1 | `\iint` (limits like `\int`) |
| Function | 4 | `\arcsin \arccos \arctan`, `\arg` (amendment 1) |
| Punctuation | 2 | `; :` |
| Greek | 20 | `\zeta \eta \iota \kappa \nu \xi \upsilon \chi \psi \vartheta \varpi \varrho \varsigma \Gamma \Theta \Lambda \Xi \Upsilon \Phi \Psi` |

The exact order is the table in `crates/math/src/vocabulary.rs` (and the
label list of `schema/math-result.v1.json`). `\not\ni`, `\notin` and
`\nexists` are one symbol each, whose ink has several strokes, like `\neq`.

A number set is one symbol and one canonical token, `\mathbb{R}`, written
without spaces like `\not\ni`: canonical LaTeX separates tokens with
spaces, so `\mathbb R` would read as two tokens, and `\mathbb{R}` is also
valid LaTeX and the label of the cursive engine. The class `Set` keeps the
number sets apart from letters: they are operands, never variable names.
Their scripts are ordinary `Sub` and `Sup` relations,
`\mathbb{R} _ { + } ^ { * }`, and the structure checks accept a lone sign
as the script of a set.
`\arg` is a function name like `\sin` and takes an argument.

### Decorations

A decoration is one symbol over or under a group, a new layout node:

```text
atom       = … | decoration
decoration = ("\vec" | "\overrightarrow" | "\overleftarrow" | "\overline"
             | "\underline" | "\mathbf" | "\boldsymbol") argument
```

In the label graph the decoration links to the first symbol of its group by
`Below` (`\overrightarrow`, `\overleftarrow`, `\overline`) or `Above`
(`\underline`). Scripts attach to the decorated group, by `Sub` and `Sup`
on the decoration: `\vec { e } _ { x }`. Reading order is the decoration,
its group, then its subscript and superscript. In MathML the group and the
mark form `<mover accent="true">` (`<munder accentunder="true">` for the
underline), the mark carrying `data-symbol`.

The ink of a short and a long arrow is the same gesture, so there is one
label, `\overrightarrow`. Canonical LaTeX writes `\vec { u }` when the
group has one symbol and `\overrightarrow { A B }` otherwise.

Validity rules, in addition to those of v1:

- a decoration has its group (`Below`, or `Above` for `\underline`), not
  the other one, and no `Inside`; it may have `Sub` and `Sup`;
- `\iint`, like `\int`, may have `Above` and `Below` limits, which map to
  the canonical `Sub` and `Sup`;
- `-` keeps its v1 rule: a bar with only `Below` is an incomplete fraction,
  not an overline.

### Input spellings of v2

Read on input, never written:

| Input | Canonical |
| --- | --- |
| `\vec{AB}`, `\overrightarrow{u}` | `\overrightarrow { A B }`, `\vec { u }` |
| `\mathbf{u}`, `\boldsymbol{u}`, `\vec{\mathbf{u}}` | `\vec { u }` (bold has no handwritten form: a bold letter is a vector) |
| `\|`, `\Vert`, `‖` | `\lVert` when no norm is open, then `\rVert`; after `\left` and `\right`, as they say |
| `\vec{i}`, `\vec{j}` | `\vec { \imath }`, `\vec { \jmath }` |
| `\lnot`, `\owns`, `\not\owns`, `\not\in`, `\not\exists`, `\not=` | `\neg`, `\ni`, `\not\ni`, `\notin`, `\nexists`, `\neq` |
| `\larr`, `\gets`, `\lArr`, `\impliedby`, `\lrarr`, `\lrArr`, `\iff`, `\implies`, `\land`, `\colon` | `\leftarrow`, `\leftarrow`, `\Leftarrow`, `\Leftarrow`, `\leftrightarrow`, `\Leftrightarrow`, `\Leftrightarrow`, `\Rightarrow`, `\wedge`, `:` |
| `\operatorname{arcsin}` and the like | `\arcsin` |
| `\mathbb R`, `\mathbb{ R }`, `\R` (and `\N \Z \D \Q \C`) | `\mathbb{R}` (and the other sets) |
| `\ast`, `∗` | `*` |
| `ϵ`, `ϕ` and the Unicode characters of the new symbols | their command |
| `^{\prime}`, `^{\prime\prime}`, `^{\doubleprime}` | primes after the base, `f '` |

The prime rule is the only canonical change: v1 reads `f^\prime` as
`f ^ { ' }`, v2 as `f '`, as handwriting is read. `\;` and `\:` stay
spacing commands; the symbols are the characters `;` and `:`.

### Reading earlier references

`latex::parse` and `latex::normalize` read v2. `latex::parse_version`
reads a version exactly as specified: v1 rejects every v2 command and
character, and keeps the v1 prime form. A prompt list is normalised under
the version it was written for (`inkrec math-prompts`: lists math-v1 to
math-v4 and math-eval-v1 are v1, later lists v2). No current list has a
prime superscript, so their canonical forms are the same under both.

Corpus manifests name their vocabulary; feature extraction for training
(`inkrec math-symbols`, `math-pairs`) uses its classes, so a v1 corpus
still trains a 118-class model.

Out of v2 ([ADR 0039](../adr/0039-math-vocabulary-v2.md#5-out-of-v2)):
column vectors and matrices, bold on output, `\varkappa`, `\varUpsilon`,
Ɛ, and separate classes for `\varepsilon` and `\varphi` (`*` was out
of v2 until amendment 1). `\mathbb` of any other letter is rejected, and
`\mathbf{R}` stays a vector: bold has no handwritten form.

## Versioning

This spec defines vocabularies v1 and v2. Adding a symbol at the end of the list, or an alias, is compatible.
Removing or renaming a symbol, changing a canonical spelling or a relation
mapping is not, and needs a new version and a note in the ADR log.
