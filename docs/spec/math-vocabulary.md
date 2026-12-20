# Maths vocabulary, LaTeX subset and label graphs v1

- Task: [M8.3 · #102](https://github.com/InkCommons/inkcommons-recognition/issues/102)
- Decision: [ADR 0022](../adr/0022-mathematical-expressions-scope.md)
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
are rejected. They are not dropped silently.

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

## Versioning

This is vocabulary v1. Adding a symbol at the end of the list, or an alias, is compatible.
Removing or renaming a symbol, changing a canonical spelling or a relation
mapping is not, and needs a new version and a note in the ADR log.
