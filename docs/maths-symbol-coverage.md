# Maths symbol coverage: the formula editor's on-screen maths keyboard

- Status: audit of 2026-12-19, no training. Plan and staging at the end.
- Update 2026-12-20: [ADR 0039](adr/0039-math-vocabulary-v2.md) is
  accepted and [vocabulary v2](spec/math-vocabulary.md#vocabulary-v2) is
  implemented: the 55 classes below, decorations by `Below` and `Above`,
  `\vec` and `\overrightarrow` as the two canonical spellings of one
  arrow, bold and `\|` read as vectors and norms, and primes after their
  base. The Vocabulary column now reads ✓ for every v2 symbol; the tables
  below still show the audit of v1. Grammar `inksynth-math-3`
  (`crates/synth/src/formula/v2.rs`, config `data/synth/math-m812.toml`)
  writes every v2 symbol in eleven computed templates, drawn by the engine
  at `7a5a3e9`; the prior is rebuilt from its corpus in the M8.12 run
  (`eval/thresholds/m8.12.toml`).
- Scope: the symbols the on-screen maths keyboard of the formula editor in
  the website demo offers, and vectors as used in French secondary school
  and physics.
- Update: the Engine column follows `inkcommons-cursive` at `5e3ac96`
  (#37). Since `8ace193` (#28): own forms for ϵ ϑ ϕ ϖ ϱ ς, labelled as their
  v1 letter, and ψ Γ Θ Λ Φ Ψ in the formula path. Since `1831a5c` (#26): an
  empty group or an editor placeholder is an empty box. Since `0b4ac02`: a
  prime is a full-size stroke at the top right of its base, `f^{\prime}` is
  drawn like `f'`, and `\circ` ∘ (not a keyboard row) is drawn beyond v1.
  Since `94097dd` (#31): the vector work of (a) below, with `\vec`,
  `\overrightarrow`, `\overleftarrow`, `\overline`, `\underline`, ‖, ∧,
  ⊥, ı, ȷ, `;` and `:` in formulas, ∗ for `\ast`, and `\mathrm{abs}(x)`
  written between bars. Since `a3a432d` (#32): `\doubleprime` and ″ are two
  primes. Since `bca0425` (#33): logic, sets, ∂, ∬ and the arc and
  hyperbolic functions. Since `39bb8c4` (#34): ζ η ι κ ϰ ν ξ υ χ ο Ξ Υ.
  Since `e303c0e` (#35): `pmatrix`, `bmatrix` and `vmatrix`. Since
  `cd9ed42` (#36): ℕ ℤ 𝔻 ℚ ℝ ℂ, `\bar` `\hat` `\tilde` `\dot` `\ddot`,
  `\setminus`, `\Colon`, ∇, ∮, `\sec`, `\csc` and the negated relations
  (other `\not` uses are still refused). Since `5e3ac96` (#37): `\char`
  codes, Greek capitals drawn like Latin ones read as Latin capitals, as in
  recognition, and Ɛ. Bold is drawn plain for now, pending a maintainer
  decision (plain, an arrow for vectors, or an underline). None
  of these is in vocabulary v1, so synthetic training still leaves them
  out. Other layers are unchanged.
- Bases audited: this repository at `045152f` (vocabulary v1,
  `inksynth-math-1`, the M8.11c prior), `inkcommons-cursive` at `6cc067b` (the
  website embeds `60cc5a8d`, which has the same symbol list), and
  `inkcommons.github.io` at `main` (formula editor 0.111.4, vendored, with its
  default keyboard layouts).

Each row is checked in six layers:

| Layer | What is checked | Where |
| --- | --- | --- |
| Vocabulary | Is the symbol in the 118 output classes of [vocabulary v1](spec/math-vocabulary.md)? Does the canonicaliser accept the editor's spelling, and what does it produce? | `crates/math` |
| Grammar | Does `inksynth-math-1` write it? A census of 20,000 pages (76,300 lines, seed 7) | `crates/synth/src/formula.rs` |
| Prior | Does the M8.11c LaTeX trigram prior contain it? It is built from the grammar's training lines, so this column always equals the grammar column | `crates/recognizer/src/math_prior.rs` |
| Engine | Does the cursive engine's formula path (LaTeX in, ink out) have a glyph with a stroke order? | `inkcommons-cursive` `src/math/` |
| Editor | Does the keyboard have a key for it, and do both the recognition canonicaliser and the engine accept the LaTeX that the key writes? | site `recognition/demo/formula-edit.js`, `vendor/` |
| Lists | Is it in at least one capture prompt? Counts only, from `data/prompts/math-v1..v3.toml` and `math-eval-v1.toml` (160 prompts). No capture was read | `data/prompts/` |

Legend: ✓ supported; ~ partial, explained in the note (an alias onto another
symbol, a key whose LaTeX is rejected on one side, a glyph only in the
engine's plain-text path); ✗ missing. The Editor column assumes the
canonicaliser aliases of the companion PR, which adds `\exponentialE`,
`\mathrm{d}`, `\char"0391` and the other spellings listed in the
[vocabulary spec](spec/math-vocabulary.md).

## Summary

Vectors, 16 constructs:

| Layer | ✓ | ~ | ✗ |
| --- | --: | --: | --: |
| Vocabulary v1 and canonicaliser | 0 | 2 | 14 |
| Synthetic grammar (inksynth-math-1) | 0 | 2 | 14 |
| LaTeX prior (M8.11c) | 0 | 2 | 14 |
| Cursive engine (formula path) | 15 | 1 | 0 |
| Formula editor round trip | 0 | 11 | 5 |
| Capture prompt lists | 0 | 0 | 16 |

The other keyboard symbols, 81 rows:

| Layer | ✓ | ~ | ✗ |
| --- | --: | --: | --: |
| Vocabulary v1 and canonicaliser | 35 | 4 | 42 |
| Synthetic grammar (inksynth-math-1) | 35 | 3 | 43 |
| LaTeX prior (M8.11c) | 35 | 3 | 43 |
| Cursive engine (formula path) | 81 | 0 | 0 |
| Formula editor round trip | 36 | 43 | 2 |
| Capture prompt lists | 27 | 0 | 54 |

In short:

- The **model side** (vocabulary, grammar, prior) covers the 118 symbols of
  v1, and the grammar writes every one of them. Outside v1 nothing exists:
  set theory, logic, double arrows, ∂, ∬, the decorations, half the Greek
  alphabet and all of vectors. The canonicaliser rejects them by design: the
  spec places accents, vector arrows, matrices and environments outside v1.
- The **cursive engine** draws the same set in its formula path. Since
  `8ace193` it also draws the Greek variant forms, plus ψ Γ Θ Λ Φ Ψ.
  Since `5e3ac96` it draws all 81 keyboard rows and reads the editor's
  `\char` and `\Kappa` spellings. It draws 15 of the 16 vector constructs:
  bold is drawn plain for now, pending a maintainer decision.
- The **formula editor** offers almost everything, but most of what it
  writes is rejected downstream. It sends the LaTeX to the engine without
  any rewriting, and the engine is the website's only canonicaliser.
- The **prompt lists** stay within v1, because `inkrec math-prompts`
  rejects any other formula. No prompt has a vector, a set or a logic
  symbol. `\tau`, `\exp`, `\delta`, `\epsilon`, `\phi`, `\Pi`, `\Sigma` and
  `\Omega` are in v1 but in no prompt, or almost none.

## Vectors

Vector support is absent from every layer except the editor. The editor
writes `\vec`, `\overrightarrow` and `\overleftarrow`, and the norm as
`\left\Vert…\right\Vert`. The rest of the chain rejects all of these.

| Construct | Vocab. | Grammar | Prior | Engine | Editor | Lists | Editor key and LaTeX |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | --- |
| `\vec{u}` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | long-press option on the `\overrightarrow` key; kept as `\vec{u}` |
| `\overrightarrow{AB}` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\overrightarrow{#@}` |
| `\overleftarrow{AB}` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | Shift: `\overleftarrow{#@}` |
| `\lVert\vec{u}\rVert`, `\lVert\overrightarrow{AB}\rVert` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\left\Vert#0\right\Vert`; `\|`, `\Vert`, `\lVert` kept as typed |
| `\vec{u}\cdot\vec{v}` | ~ | ~ | ~ | ✓ | ~ | ✗ | `\cdot` key; recognition reads only the dot |
| `\vec{u}\wedge\vec{v}` | ✗ | ✗ | ✗ | ✓ | ✗ | ✗ | no key (nearest: `\land`) |
| `\vec{u}\times\vec{v}` | ~ | ~ | ~ | ✓ | ~ | ✗ | `\times`; recognition reads only the cross |
| `\vec{0}` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\vec` option over `0` |
| `\vec{\imath}` `\vec{\jmath}` `\vec{k}` | ✗ | ✗ | ✗ | ✓ | ✗ | ✗ | no key for ı ȷ (the `i` key gives `\imaginaryI`) |
| `\vec{e}_x` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\vec` option plus the subscript key |
| `\begin{pmatrix}x\\y\end{pmatrix}` | ✗ | ✗ | ✗ | ✓ | ✗ | ✗ | no matrix key; the editor menu is turned off. The engine writes pmatrix, bmatrix and vmatrix since `e303c0e` |
| `(x\,;y)` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `;` is Shift on `,`; no `\,` key |
| `\overrightarrow{AB}=\overrightarrow{AC}+\overrightarrow{CB}` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | as `\overrightarrow` |
| `\vec{u}\perp\vec{v}` | ✗ | ✗ | ✗ | ✓ | ✗ | ✗ | no `\perp` key |
| `\vec{u}=k\vec{v}` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | as `\vec` |
| `\mathbf{u}`, `\boldsymbol{u}` | ✗ | ✗ | ✗ | ~ | ✗ | ✗ | no key (bold menu turned off); the engine draws it plain for now, pending a maintainer decision (plain, an arrow for vectors, or an underline) |

What exists, layer by layer:

- **Vocabulary and canonicaliser.** No accent symbol, no ‖, no `\wedge`, no
  `\perp`, no ı or ȷ, and no `;`. The label graph has the six CROHME
  relations (`Right Sup Sub Above Below Inside`) and nothing for a decoration
  over a group. `\mathbf` is an unknown command, and `\begin` is rejected
  as an environment. Only `\cdot`, `\times`, `|` and the letters exist.
- **Grammar and prior.** Zero vector lines. The grammar has no physics
  vector template either (`F = m a` is written without arrows).
- **Cursive engine.** No `\vec`, no over-arrow, and nothing that measures a
  group to size a decoration. The only arrow is `\to`, a fixed glyph 12 grid
  units wide that never stretches. Its taught form is the shaft from left to
  right, then the head as a second stroke; a variant draws the shaft and
  upper barb as one stroke, then the lower barb. No ∧, ⊥, ‖ or ȷ. ı exists
  only in the text path, and so does `;`. There is no multi-row layout
  (parentheses do stretch to the height of their content). `\mathbf{u}` is
  drawn as `u`, and the bold is lost without a warning. (Audit state. Since
  `94097dd` and `e303c0e`, cursive #31 and #35, the engine has all of this
  except the bold; see (a).)
- **Editor.** See the table. Its context menu is turned off in the demo,
  so its insert-matrix and bold entries are not available.
- **Lists.** Zero prompts. A vector prompt cannot be added to a checked list
  before a vocabulary v2 exists.

### Proposed representation (vocabulary v2)

Drafted as [ADR 0039](adr/0039-math-vocabulary-v2.md), accepted (2026-12-20, maintainer decision).

1. **One over-arrow label for ink**, `\overrightarrow`, linked by `Below` to
   the first symbol of the row it decorates. This is the same pattern as a
   fraction bar's denominator, so the six CROHME relations are kept and no
   new relation class is needed. A valid arrow has `Below` and no `Above` or
   `Inside`. It may carry `Sub` and `Sup`: `\vec{e}_x` gives the arrow
   `Sub x`, and `\lVert\vec{u}\rVert^2` attaches the square to `\rVert`.
   `\overleftarrow` is a second label with the same rule.
2. **Canonical LaTeX picks the spelling from the argument.** An argument
   of one symbol gives `\vec { u }`; anything longer gives
   `\overrightarrow { A B }`. The ink is the same arrow, and only its length
   differs. As input, `\vec{AB}` normalises to `\overrightarrow { A B }` and
   `\overrightarrow{u}` to `\vec { u }`.
3. **Bold letters on input only.** `\mathbf{u}`, `\boldsymbol{u}` and
   `\vec{\mathbf{u}}` give `\vec { u }`. Handwriting has no bold, so a
   result never contains `\mathbf`. This is a canonicalisation choice: a
   bold `\mathbf{x}` meaning something other than a vector would be misread.
   It belongs in the ADR for v2.
4. **Norm.** `\lVert` and `\rVert` become two delimiter symbols, like
   `( )`. `\|`, `\Vert`, `\left\Vert … \right\Vert` and the Unicode `‖` are
   aliases.
5. **New ordinary symbols:**
   - `\wedge` (∧, the French cross product)
   - `\perp` (⊥)
   - `\imath` and `\jmath` (ı, ȷ)
   - `;`, needed for French coordinates `A ( 1 ; 2 )`; the `\,` before it
     is ignored as today
   - `\times` stays distinct from `\wedge`, because they are written
     differently
6. **Unit vectors.** `\vec{i}` normalises to `\vec { \imath }`, and
   `\vec{j}` likewise. A writer may or may not dot the i under an arrow.
   Ink-wise, a dot under an arrow is absorbed by the letter.
7. **Column vectors** (`\begin{pmatrix}x\\y\end{pmatrix}`) need a
   multi-row layout node. That is new structure in the tree, the graph and
   both renderers, and is out of reach for v2. Keep them for a later
   milestone with its own ADR, after the over-arrow works. Until then,
   coordinates are written on one line: `\vec{u} ( 3 ; - 2 )`.

### (a) Cursive engine work (sent to the engine agent)

Done in `inkcommons-cursive` #31 (`94097dd`); the column vector in #35
(`e303c0e`). The
label graph puts the group Below the mark (Above for `\underline`), as in
the vocabulary v2 draft.

1. An accent node for `\vec`, `\overrightarrow` and `\overleftarrow`, and
   with the same mechanics `\overline` and `\underline`. It measures the
   ink box of its argument.
   - `\vec`: about one letter wide plus a small margin, centred.
   - `\overrightarrow`: from the group's left edge to its right edge, with
     a slight overhang.
   - Height: a fixed gap above the top of the group's ink, so the arrow is
     higher over capitals and ascenders.
   - Scripts attach to the accent node, so in `\vec{e}_x` the arrow covers
     `e` only.
2. Stroke order:
   - The letters of the group come first, then the shaft from left to
     right, then the head as a separate stroke (both barbs in one).
   - A variant draws the shaft and upper barb in one stroke, as `\to` does.
   - A second order variant leaves every arrow of a line until the end of
     the line, as French pupils add accents (see
     [delayed marks](spec/delayed-marks.md)). The synthetic grammar needs
     both orders.
3. Glyphs: ∧, ⊥, ‖ as a stretched delimiter, ı, ȷ, and `;` in the formula
   path.
4. Aliases: the editor's norm spellings, `\mathbf`/`\boldsymbol` as `\vec`
   (as an option), and `\vec{i}` → `\vec{\imath}`.
5. Later: column vectors, once there is a multi-row layout.

### (b) Grammar rules and vocabulary (M8.12, not M8.11e)

All of this adds output classes, so it needs vocabulary v2 and a new
training. Nothing of it can enter M8.11e (see *Staging*). New templates for
`inksynth-math-2`, using the v2 tokens above:

| Template | Example lines |
| --- | --- |
| Chasles | `\overrightarrow{AB} = \overrightarrow{AC} + \overrightarrow{CB}`, `\overrightarrow{MA} + \overrightarrow{MB} = \vec{0}` |
| Coordinates | `A ( 2 ; - 1 )`, `\overrightarrow{AB} ( x_B - x_A ; y_B - y_A )`, `\vec{u} ( 3 ; 4 )` |
| Norm | `\lVert \vec{u} \rVert = \sqrt{3^2 + 4^2} = 5`, `AB = \lVert \overrightarrow{AB} \rVert` |
| Dot product | `\vec{u} \cdot \vec{v} = x x' + y y'`, `\vec{u} \cdot \vec{v} = \lVert\vec{u}\rVert \times \lVert\vec{v}\rVert \times \cos \theta` |
| Collinearity, orthogonality | `\vec{u} = k \vec{v}`, `\vec{u} \perp \vec{v}`, `\vec{u} \cdot \vec{v} = 0` |
| Cross product | `\vec{u} \wedge \vec{v} = - \vec{v} \wedge \vec{u}`, `\vec{u} \times \vec{v} = \vec{0}` |
| Bases | `\vec{u} = 2 \vec{\imath} - 3 \vec{\jmath}`, `\overrightarrow{OM} = x \vec{\imath} + y \vec{\jmath} + z \vec{k}`, `\vec{e}_x \cdot \vec{e}_y = 0` |
| Physics | `\vec{F} = m \vec{a}`, `\vec{p} = m \vec{v}`, `\sum \vec{F} = \vec{0}`, `\vec{P} = m \vec{g}` |

Generation rules:

- Points are capitals A to P, avoiding `O` except as the origin.
- Vectors are u, v, w, and in physics F, a, v, p, g.
- An arrow is written right after its group in about 70 % of lines and
  after the whole line in the rest. This follows the engine's order
  variant.
- Some lines keep the same group twice (`\overrightarrow{AB}` on both
  sides), so the model learns that the arrow's length follows the group.
- Vector templates should be about 10 % of pages, so the v1 symbols keep
  their share.

### (c) Held-out vector prompt list (draft)

A future list `math-vec-v1`. Each prompt carries its split, as list 4
does: 10 `dev` prompts for model selection and 20 `test` prompts, read once.
None is ever used for training. The grammar must be tested never to write
any of them, as M8.11e does for list 4. It becomes a checked TOML file only
when vocabulary v2 exists. Until then the formulas are here:

| Id | Split | LaTeX |
| --- | --- | --- |
| v01 | dev | `\vec{u} + \vec{v} = \vec{w}` |
| v02 | dev | `\overrightarrow{AB} = \overrightarrow{AC} + \overrightarrow{CB}` |
| v03 | dev | `\lVert \vec{u} \rVert = \sqrt{x^2 + y^2}` |
| v04 | dev | `\vec{u} \cdot \vec{v} = x x' + y y'` |
| v05 | dev | `\vec{u} = k \vec{v}` |
| v06 | dev | `A(1\,;2)` |
| v07 | dev | `\vec{u} = 2 \vec{\imath} - 3 \vec{\jmath}` |
| v08 | dev | `\overrightarrow{BA} = - \overrightarrow{AB}` |
| v09 | dev | `\vec{u} \perp \vec{v}` |
| v10 | dev | `\vec{F} = m \vec{a}` |
| v11 | test | `\overrightarrow{AB}(x_B - x_A\,;y_B - y_A)` |
| v12 | test | `\lVert \overrightarrow{AB} \rVert = \sqrt{(x_B - x_A)^2 + (y_B - y_A)^2}` |
| v13 | test | `\vec{u} \cdot \vec{v} = \lVert \vec{u} \rVert \times \lVert \vec{v} \rVert \times \cos \theta` |
| v14 | test | `\vec{u} \wedge \vec{v} = - \vec{v} \wedge \vec{u}` |
| v15 | test | `\vec{u} \times \vec{v} = \vec{0}` |
| v16 | test | `\vec{e}_x \cdot \vec{e}_y = 0` |
| v17 | test | `\overrightarrow{AM} = t \overrightarrow{AB}` |
| v18 | test | `\overrightarrow{OM} = x \vec{\imath} + y \vec{\jmath} + z \vec{k}` |
| v19 | test | `\lVert k \vec{u} \rVert = \|k\| \lVert \vec{u} \rVert` |
| v20 | test | `\overleftarrow{AB} = \overrightarrow{BA}` |
| v21 | test | `\overrightarrow{MA} + \overrightarrow{MB} = \vec{0}` |
| v22 | test | `\vec{u} \cdot (\vec{v} + \vec{w}) = \vec{u} \cdot \vec{v} + \vec{u} \cdot \vec{w}` |
| v23 | test | `\vec{u}\begin{pmatrix}3\\-2\end{pmatrix}` |
| v24 | test | `\vec{w}\begin{pmatrix}1\\0\\-1\end{pmatrix}` |
| v25 | test | `\overrightarrow{AB} \perp \overrightarrow{AC}` |
| v26 | test | `\vec{p} = m \vec{v}` |
| v27 | test | `\lVert \vec{u} + \vec{v} \rVert^2 = \lVert \vec{u} \rVert^2 + 2 \vec{u} \cdot \vec{v} + \lVert \vec{v} \rVert^2` |
| v28 | test | `\vec{u} \wedge \vec{v} = \lVert \vec{u} \rVert \lVert \vec{v} \rVert \sin \theta \, \vec{n}` |
| v29 | test | `B(-3\,;5)` |
| v30 | test | `\sum \vec{F} = \vec{0}` |

Each formula combines several of the constructs above. Together they cover
`\vec` and `\overrightarrow` at several lengths, both norms, both products,
`\vec{0}`, ı and ȷ, `\vec{e}_x`, coordinates with `;`, Chasles,
orthogonality and collinearity, and column vectors (v23, v24, test only;
they need a multi-row layout).

## The other keyboard symbols


### Functions

| Symbol | Vocab. | Grammar | Prior | Engine | Editor | Lists | Editor emits | Note |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | --- | --- |
| `\sin` `\cos` | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\sin`, `\cos` |  |
| `\tan` | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\tan` | in 2 of 160 prompts |
| `\sin^{-1}` `\cos^{-1}` `\tan^{-1}` | ✓ | ✗ | ✗ | ✓ | ✓ | ✗ | Shift: `\sin^{-1}` | a function with a superscript; the grammar never writes `^ { - 1 }` after a function |
| `\arcsin` `\arccos` `\arctan` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\arctan` (option only) | no key for `\arcsin`, `\arccos`; the engine writes all three since `bca0425` |
| `\ln` `\log` | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\ln`, `\log` |  |
| `\log_{10}` | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | Shift: `\log_{10}` |  |
| `\exp` | ✓ | ✓ | ✓ | ✓ | ~ | ✓ | `\exp\left(#0\right)` | 130 of 76,300 grammar lines; an empty placeholder blocks the rewrite (site fix) |
| `\lim`, `\lim_{x\to\infty}` | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\lim_{#?}`, Shift: `\lim_{x\to\infty}` |  |
| e | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\exponentialE` | alias added (PR below) |
| `\pi` | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\pi` |  |
| `\tau` | ✓ | ✓ | ✓ | ✓ | ✓ | ✗ | Shift on π: `\tau` | 67 of 76,300 grammar lines |
| `\infty` | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\infty` |  |

### Delimiters

| Symbol | Vocab. | Grammar | Prior | Engine | Editor | Lists | Editor emits | Note |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | --- | --- |
| `\|x\|` (absolute value) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\left\vert#0\right\vert` | the other abs key, `\mathrm{abs}\left(#0\right)`, is rejected by recognition; the engine writes it between two bars since `94097dd` |
| `\lVert x\rVert` (norm) | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\left\Vert#0\right\Vert` | the engine writes it since `94097dd` |
| `\mid` | ~ | ~ | ~ | ✓ | ✗ | ✗ | no key | alias of `\|`: one bar symbol, in recognition and the engine |

### Arrows, logic

| Symbol | Vocab. | Grammar | Prior | Engine | Editor | Lists | Editor emits | Note |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | --- | --- |
| `\to` | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\rightarrow` | alias |
| `\Rightarrow` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | Shift: `\Rightarrow` | the engine writes it since `bca0425` |
| `\leftarrow` `\Leftarrow` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\larr`, `\lArr` | old alias names |
| `\leftrightarrow` `\Leftrightarrow` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\lrArr`, `\leftrightarrow`, `\Leftrightarrow` |  |
| `\exists` `\nexists` `\forall` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\exists`, `\nexists`, `\forall` |  |
| `\neg` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\lnot` |  |
| `!` (factorial) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | Shift on `\vert`: `!` |  |

### Sets

| Symbol | Vocab. | Grammar | Prior | Engine | Editor | Lists | Editor emits | Note |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | --- | --- |
| `\in` `\notin` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\in`, `\notin` |  |
| `\ni` `\not\ni` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\ni`, `\not\owns` |  |
| `A^{\complement}` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `#@^{\complement}` | superscript form |
| `\cup` `\cap` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\cup`, `\cap` |  |
| `\subset` `\subseteq` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\subset`, Shift: `\subseteq` |  |

### Decorations

| Symbol | Vocab. | Grammar | Prior | Engine | Editor | Lists | Editor emits | Note |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | --- | --- |
| `\overrightarrow{AB}` `\overleftarrow{AB}` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\overrightarrow{#@}`, Shift: `\overleftarrow{#@}` | see Vectors |
| `\overline{x}` `\underline{x}` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\overline{#@}`, `\underline{#@}` | the engine writes them since `94097dd` |
| `f'` | ✓ | ✓ | ✓ | ✓ | ~ | ✓ | `#@^{\prime}` | recognition reads `f ^ { ' }`, while handwriting is read `f '` (decision below); since `0b4ac02` the engine draws `f^{\prime}` like `f'` |
| `f''` | ✓ | ✓ | ✓ | ✓ | ✓ | ✗ | `#@^{\doubleprime}` | both read `\doubleprime` as two primes, `f ^ { ' ' }` (recognition #233, engine `a3a432d`) |

### Calculus

| Symbol | Vocab. | Grammar | Prior | Engine | Editor | Lists | Editor emits | Note |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | --- | --- |
| `\int` | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\int` |  |
| `\iint` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | Shift: `\iint` |  |
| d, `\mathrm{d}` | ~ | ✓ | ✓ | ✓ | ✓ | ✓ | `\mathrm{d}` | one `d` symbol; upright and italic are not told apart. `\mathrm{d}` is accepted (PR below) |
| `\partial` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\partial` |  |

### Punctuation

| Symbol | Vocab. | Grammar | Prior | Engine | Editor | Lists | Editor emits | Note |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | --- | --- |
| `,` | ✓ | ✓ | ✓ | ✓ | ✓ | ✗ | `,` |  |
| `;` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | Shift on `,`: `;` | the engine writes it in formulas since `94097dd` |
| `:` `::` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\colon`, `\Colon`, option `:` | the engine writes `:` and `\colon` as two dots since `94097dd`, and `\Colon` since `cd9ed42` |
| `\cdot` | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\cdot` |  |
| `*` | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | Shift on `\cdot`: `\ast` | the engine writes ∗ since `94097dd` |

### Greek lowercase

| Symbol | Vocab. | Grammar | Prior | Engine | Editor | Lists | Editor emits | Note |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | --- | --- |
| `\alpha` α | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\alpha` |  |
| `\beta` β | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\beta` |  |
| `\gamma` γ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\gamma` |  |
| `\delta` δ | ✓ | ✓ | ✓ | ✓ | ✓ | ✗ | `\delta` |  |
| `\epsilon` ε | ✓ | ✓ | ✓ | ✓ | ✓ | ✗ | `\epsilon` |  |
| `\theta` θ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\theta` |  |
| `\lambda` λ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\lambda` |  |
| `\mu` μ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\mu` |  |
| `\rho` ρ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\rho` |  |
| `\sigma` σ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\sigma` |  |
| `\phi` φ | ✓ | ✓ | ✓ | ✓ | ✓ | ✗ | `\phi` |  |
| `\omega` ω | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\omega` |  |
| `\zeta` ζ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\zeta` | the engine writes it since `39bb8c4` |
| `\eta` η | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\eta` | the engine writes it since `39bb8c4` |
| `\iota` ι | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\iota` | the engine writes it since `39bb8c4` |
| `\kappa` κ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\kappa` | the engine writes it since `39bb8c4` |
| `\nu` ν | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\nu` | the engine writes it since `39bb8c4` |
| `\xi` ξ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\xi` | the engine writes it since `39bb8c4` |
| `\upsilon` υ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\upsilon` | the engine writes it since `39bb8c4` |
| `\chi` χ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\chi` | the engine writes it since `39bb8c4` |
| `\psi` ψ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\psi` | the engine writes it since `8ace193` |
| `\omicron` ο | ✓ | ✓ | ✓ | ✓ | ✓ | ✗ | `\omicron` | read as Latin o (PR below); the engine writes it since `39bb8c4`, labelled o since `5e3ac96` |
| `\varepsilon` ϵ | ~ | ~ | ~ | ✓ | ✓ | ✗ | `\varepsilon` | alias of `\epsilon` by design (one handwritten letter); the engine draws its own form since `8ace193`, labelled `\epsilon` |
| `\varphi` ϕ | ~ | ~ | ~ | ✓ | ✓ | ✗ | `\varphi` | alias of `\phi`; own form in the engine, labelled `\phi` |
| `\vartheta` ϑ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\vartheta` | own form in the engine since `8ace193`, labelled `\theta` |
| `\varpi` ϖ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\varpi` | own form in the engine, labelled `\pi` |
| `\varrho` ϱ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\varrho` | own form in the engine, labelled `\rho` |
| `\varsigma` ς | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\varsigma` | own form in the engine, labelled `\sigma` |
| `\varkappa` ϰ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\varkappa` | the engine writes it since `39bb8c4` |

### Greek uppercase

| Symbol | Vocab. | Grammar | Prior | Engine | Editor | Lists | Editor emits | Note |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | --- | --- |
| `\Delta` Δ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\Delta` |  |
| `\Pi` `\Sigma` `\Omega` | ✓ | ✓ | ✓ | ✓ | ✓ | ✗ | `\Pi`, `\Sigma`, `\Omega` | as letters; ∑ and ∏ are in the lists |
| `\Gamma` Γ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\Gamma` | the engine writes it since `8ace193` |
| `\Theta` Θ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\Theta` | the engine writes it since `8ace193` |
| `\Lambda` Λ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\Lambda` | the engine writes it since `8ace193` |
| `\Phi` Φ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\Phi` | the engine writes it since `8ace193` |
| `\Psi` Ψ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\Psi` | the engine writes it since `8ace193` |
| `\Xi` Ξ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\Xi` | the engine writes it since `39bb8c4` |
| `\Upsilon` Υ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\Upsilon` | the engine writes it since `39bb8c4` |
| Α Β Ε Ζ Η Ι Κ Μ Ν Ο Ρ Τ Χ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `\char\"0391` … `\char\"03A7`; Κ: `\Kappa` | read as Latin capitals by recognition and, since `5e3ac96`, by the engine |
| ϒ (`\varUpsilon`) | ✗ | ✗ | ✗ | ✓ | ✗ | ✗ | no key | the engine writes it as Υ since `39bb8c4` |
| Ɛ | ✗ | ✗ | ✗ | ✓ | ~ | ✗ | `\char\"0190` | Latin capital open E (U+0190), not Greek; the engine draws it since `5e3ac96`, labelled Ɛ (outside v1) |

Greek capitals drawn like Latin ones (Α Β Ε Ζ Η Ι Κ Μ Ν Ο Ρ Τ Χ) are not
separate symbols. Ink cannot tell them apart, so they are canonicalised to
the Latin capital, and lowercase omicron to `o`. The formula editor writes
them as `\char"0391` and so on, and Κ as `\Kappa`. The recognition
canonicaliser now reads all of these, and so does the engine since
`5e3ac96` (cursive #37).

## Round-trip findings

How the demo works:

- A reading's « Use » button sets the editor value with the reading's
  canonical LaTeX (`recognition/demo/demo.js`).
- « Rewrite in cursive » sends `field.value` to the engine unchanged
  (`recognition/demo/formula-edit.js`).
- To compare readings, the demo also runs them through the engine.

The recognition canonicaliser is not used on the website. The editor reads
every spelling and writes it back as typed, so canonical output from the
recogniser always loads, because every v1 token is editor LaTeX. The
problems are all in the other direction, from the editor to the engine and
to recognition:

1. **Empty placeholders.** Keys such as `\lim_{#?}`, `\exp\left(#0\right)`
   and `x^{#?}` leave a `\placeholder{}` until the slot is filled. Up to
   engine `60cc5a8` an empty slot made the whole formula fail. Since
   `1831a5c` (`inkcommons-cursive` #26) an empty group or placeholder is an
   empty box, and the rest of the formula is written. The website picks
   this up with its engine bump.
2. **Editor spellings**: `\exponentialE`, `\mathrm{d}`, `\char"0391`,
   `\Kappa`, `\omicron`, `\lvert`, `\operatorname{…}`. Recognition now
   accepts them, and so does the engine since `5e3ac96`.
3. **`f^{\prime}`**: the prime key writes a superscript prime. Recognition
   reads `f^\prime` as `f ^ { ' }`, a deliberate and tested canonical form,
   but it reads handwritten `f'` as `f '`. The two never compare equal.
   **Decided** in ADR 0039 and done in v2: `^{\prime}`, `^{\prime\prime}` and
   `^{\doubleprime}` normalise to plain primes. That changes a canonical
   form, so it waits for a vocabulary version. Until then `\doubleprime`
   and `″` read as two primes in a group: `f^{\doubleprime}` is
   `f ^ { ' ' }`, the same as `f^{\prime\prime}`. The editor writes a
   triple prime as `^{\prime\prime\prime}`, already read.
4. **`:`, `*` and `\mathrm{abs}`.** Up to engine `0b4ac02` the engine drew
   `:` as ÷ and `*` as ×, and wrote `\mathrm{abs}(x)` as the letters « abs ».
   Since `94097dd` it writes `:` as two dots, `*` as ∗ and `\mathrm{abs}(x)`
   between bars. Recognition rejects `\mathrm{abs}` and
   `\operatorname{arcsin}` rather than spell them out.

## Staging

### Done now (no training)

- Canonicaliser input aliases, recognition PR: the editor's spellings onto
  v1 symbols. No canonical form of v1 changes, and every prompt list
  normalises as before.
- Engine: the vector work and the list of missing glyphs, aliases and bugs
  were sent to the engine agent, which owns `inkcommons-cursive`. Merged
  since: #26 (empty boxes), #28 (Greek), #30 (primes, ∘), #31 (vectors and
  the editor's symbols), #32 (double prime), #33 (logic, sets, calculus),
  #34 (Greek), #35 (matrices), #36 (number sets, accents, negations),
  #37 (`\char` spellings, Greek capitals).

### Can enter M8.11e without touching its rules

M8.11e keeps vocabulary v1 and its held-out list 4. It can take anything
that adds no output class, if its rule file allows it:

- The input aliases above. They are evaluation-side only and change no
  reference.
- Optionally, within v1, more weight for target symbols that the grammar
  writes rarely or never:
  - `\tau`: 67 of 76,300 lines
  - `\rho`: 58
  - `\delta`: 108
  - `\epsilon`: 119
  - `\exp`: 130
  - `\neq`: 117
  - `\Pi` and `\Sigma` as letters, about 260 each
  - inverse functions `\sin ^ { - 1 }`: never
  - `\log _ { 10 }`
  - `f ' '`

  That is a grammar change. It must be in M8.11e's pre-registered rules
  before training, or it waits for M8.12. The M8.11e agent decides; its
  committed rule file is not changed here.

### M8.12: vocabulary v2 and a new training

These are new output classes. [ADR 0039](adr/0039-math-vocabulary-v2.md)
is accepted (2026-12-20) and the v2 spec, canonicaliser and label-graph
rules are done. Still to come: `inksynth-math-3` templates (the name
`inksynth-math-2` is M8.11e's), a rebuilt prior, and the training. The
engine glyphs are done (all 55 classes draw at `inkcommons-cursive`
`5e3ac96`).

| Group | New symbols |
| --- | --- |
| Vectors (first) | `\overrightarrow` (projects to `\vec` for one symbol), `\overleftarrow`, `\lVert`, `\rVert`, `\wedge`, `\perp`, `\imath`, `\jmath`, `;` |
| Logic and arrows | `\Rightarrow \Leftarrow \Leftrightarrow \leftarrow \leftrightarrow \exists \nexists \forall \neg` |
| Sets | `\in \notin \ni \cup \cap \subset \subseteq \complement` (`\not\ni` as one symbol; `\mid` stays an alias of the bar, because the ink is the same) |
| Decorations | `\overline`, `\underline` (with `Below` and `Above`, like the arrow) |
| Calculus | `\partial`, `\iint` |
| Functions | `\arcsin \arccos \arctan` (each one symbol, like `\sin`) |
| Punctuation | `:` (ratio, set-builder) |
| Greek | `\zeta \eta \iota \kappa \nu \xi \upsilon \chi \psi \vartheta \varpi \varrho \varsigma \Gamma \Theta \Lambda \Xi \Upsilon \Phi \Psi` |

That is 55 new classes, 173 in all. Not proposed:

- `\varkappa`, `\varUpsilon` and Ɛ: rare, and the editor's Ɛ is Latin open
  E.
- `*`.
- Splitting `\varepsilon` from `\epsilon`, or `\varphi` from `\phi`: one
  handwritten form each, kept as aliases.

### Later, each with its own ADR

- Column vectors and matrices (multi-row layout).
- Bold on output.
- Semantic export of vectors (M8.13).

## Reproducing the counts

- Grammar census: sample 20,000 pages with `formula::sample` (seed 7,
  depth 4, 48 symbols), canonicalise each line, and count the lines that
  contain each token.
- Prompt counts: tokenise the `latex` field of each list.
- Engine and editor rows: read from the sources at the revisions above.
