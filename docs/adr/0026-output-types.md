# 0026 · Output types and character-set constraints

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-18
- Task: M2.7

## Context

The maintainer wrote « 1234567 » in the live demo and got « lsot », and
« 8910 » gave « flo ». Without the language model (LM), beam 16 still reads
« slsot » and « fglo », so the optical model is the main cause:

- the alphabet has `0` to `9`, but `data/texts/{fr,en}-words.txt` contain no
  prompt with a digit out of 20 000 per language, and the line lists only
  about 8 out of 2 000. The network almost never saw a digit;
- the alphabet has no `* < = > ^ × °` and none of `² ³ ± ÷ ≤ ≥ µ`, so
  inline expressions and many units cannot be read at all;
- the order-4 character LMs of the [research preview](../models/m2.5-research-preview.md)
  give each digit between −8.8 and −25 nats, against about −2.5 for a common
  letter. At the preview weight (0.35), every digit costs about 3 nats more
  than a letter, enough to turn « 10 » into « lo » even after retraining.

The [M2.7 baseline](../../eval/reports/m2.7-digits-baseline.md) measures
this on a synthetic numeric set.

Editors also know more than the recogniser about a field: a page number, a
price, a reference code or a short formula. They need a way to say so, and
the default must keep working for notes that mix words, numbers and
symbols.

## Decision

### 1. Output types

A recognition request names an **output type**. It constrains the classes
the decoder may emit and whether word resources apply.

| Type | Scalars it may emit | Lexicon and LM |
| --- | --- | --- |
| `auto` (default) | Every class of the alphabet | Yes, digits and operators scored as one numeric class (§3) |
| `text` | Letters, whitespace and word punctuation `' ’ ʼ ‘ - – — . , ; : ! ? " « » “ ” ( ) … & /` | Yes |
| `number` | `0`–`9`, space, `, . - − +` | No |
| `alphanumeric` | ASCII letters, `0`–`9`, space, `- / .` (codes, references, postcodes) | No |
| `inline-math` | `0`–`9`, ASCII letters, space, `+ - − × ÷ * · = ≠ < > ⩽ ⩾ ≤ ≥ ± ( ) [ ] / ^ , . % ° ² ³ µ € '` | No |

A type lists what it *may* emit. A scalar absent from the model's alphabet
is never produced, so the same table serves today's alphabet and the
extended one of M2.7b. The hyphen stays in `number` and `inline-math`
because the current alphabet writes minus with it.

Prices with `€`, dates with `/`, times with `h` and units belong to `auto`
or `inline-math`, not `number`: `number` is for amounts and quantities
typed into numeric fields. Types can be added later without changing the
mechanism; each needs a row in this table and tests.

### 2. Mechanism: a CTC class mask

Before greedy or beam decoding, the decoder sets the log probability of
every excluded class to log zero in every frame. The blank is always
allowed. Allowed scores are **not renormalised** per frame: the CTC
probability of each allowed label sequence is unchanged, so the search
ranks allowed readings exactly as the unconstrained model would, which is
the conditional reading P(text | ink, text ∈ type). Renormalising each
frame would instead inflate allowed classes wherever the model saw an
excluded one and favour insertions.

Types without words (`number`, `alphanumeric`, `inline-math`) ignore a
loaded lexicon and LM, and the WebAssembly defaults fall back to the
settings without an LM (beam 16, no bonuses). Their strings are not words
of the decoding language, and a prose LM can only harm them.

> **Note (M2.7f, [ADR 0031](0031-symbol-lm-for-types-without-words.md)).**
> A character LM trained on the numeric register (and the prose LM with the
> numeric class) was measured for these types. Under the rule frozen
> before scoring, neither replaced "no LM": the maths LM made `number`
> worse and the prose LM helped no view. The decoder gained an option
> (`BeamOptions::symbol_lm`).
>
> **Note (M2.7g, [ADR 0032](0032-per-type-lm.md)).** `inline-math` and
> `alphanumeric` now use a maths LM when the host loads one (`mathLm`).
> `number` still reads without an LM.

The mask runs in `crates/recognizer` (`decode::OutputType`,
`Options::output_type`, `BeamOptions::output_type`) for batch, dense,
greedy and incremental decoding of pen input and for the offline image
recogniser, and builds for `wasm32-unknown-unknown`.
The request's `Options::output_type` takes precedence over the beam's, as
`max_candidates` already does.

### 3. Numbers inside `auto`

In `auto` the LM must not destroy digit and symbol runs. The beam scores
**the numeric class** (ASCII digits and `+ − × ÷ * · = ≠ < > ⩽ ⩾ ≤ ≥ ± ^ ° ² ³`)
without the LM:

- each numeric scalar adds a constant `NUMERIC_LOG_PROB = ln(1/10)` (a
  uniform choice among ten digits), times the LM weight, instead of the
  LM's fallback or n-gram score;
- **except a digit right after a letter**, which the LM scores as before.
  Look-alike shapes (`l` and `1`, `o` and `0`, `S` and `5`, `Z` and `2`)
  are the main risk of a cheaper digit, and they matter inside words.
  Digits that start a token, follow another digit or follow an operator
  or punctuation get the class score. Codes such as `A12` or `H2O` keep
  the prose penalty in `auto`; `alphanumeric` reads them without it;
- the LM context of the next scalar starts after the last class-scored
  scalar, so « 1er » or « 3,5 cm » back off to the letters after the number
  as if the number were a word boundary.

Alternatives considered:

- *No penalty* (score 0): a digit would then be cheaper than any letter in
  context, and ambiguous shapes (`l`/`1`, `o`/`0`, `S`/`5`) would flip to
  digits inside words.
- *Back-off only*: n-grams with digits are almost absent from the prose
  training text, so back-off reaches the fallback (−12 nats) and keeps the
  penalty that causes the problem.
- *Rebuilding the LM with numeric text*: useful, but it ties the decoder to
  a retrained sidecar and still lets a sparse n-gram table decide between
  numbers. M2.7b compares it with the class score.

ln(1/10) is close to the LM cost of a typical letter in context, so the
optical model decides between a digit and a letter when the context does
not. M2.7e made the value a decoder option (`BeamOptions::numeric_log_prob`,
`inkrec batch --numeric-log-prob`) and tuned it on the numeric validation
split: −4 won for the M2.7b candidate by a margin within noise, so the
default stays ln(1/10) ([report](../../eval/reports/m2.7e-generator-decoding.md)).

Scalars outside the numeric class, including `, . - / % € ( )`, keep their
LM scores, because they are common in prose.

### 4. Default and compatibility

`auto` is the default in Rust, the WebAssembly API and `inkrec`. Without
an LM it is exactly the previous decoder. With an LM, a reading can change
only if some beam prefix contains a class-scored numeric scalar.
`scripts/m27-auto-identity.sh` compares this decoder with the previous one
on a 4 000-sample synthetic prose corpus (`data/texts.toml`, seed 42):

| Decoding | Splits | Samples | References with digits | Readings changed |
| --- | --- | ---: | ---: | ---: |
| Preview settings (beam 4, LM 0.35) | valid, test | 800 | 0 | 0 |
| Preview settings | train | 3 200 | 7 | 2, both with digits |
| Beam 16, no LM | valid, test | 800 | 0 | 0 |
| Greedy | valid, test | 800 | 0 | 0 |

Every digit-free reference (5 593 readings) reads byte for byte as before.
A first version scored every digit as a class, including digits right
after a letter: one digit-free line then changed (« YOUR » read `lov2`
instead of `lovR`). The in-word exception of §3 removed that change.

### 5. Results, spans and contracts

Spans are unchanged: masked decoding uses the same collapse and alignment
code, and every span still refers to the original strokes and points.

[Result v1](0003-recognition-result-v1.md) is a closed contract shared
with `inkcommons-core`, and adding a field needs a new version. This ADR
does not change it. The WebAssembly wrapper records the type on each
result as a non-enumerable `outputType` property, so hosts can read it
and `JSON.stringify` still writes a valid result v1. Hosts that store
results record the type with the other decoder settings, as the package
README already asks for beam and LM options. A persistent field belongs to
the next result contract revision (follow-up M2.7c), batched with other
contract changes as AGENTS.md requires.

### 6. Relation to mathematics (ADR 0022)

The line recogniser reads **one-dimensional inline expressions only**:
`x+2=5`, `3×4=12`, `v=d/t`, units such as `25 °C`. Superscript digits
`²` and `³` are single scalars in a line, as in `cm²` or `a²+b²=c²` typed
on a keyboard, not a layout relation. Exponents of any other shape,
fractions, roots, limits and every 2D structure stay with the
[maths recogniser](0022-mathematical-expressions-scope.md) of M8, which
returns label graphs, LaTeX and MathML for maths regions selected by page
analysis. `inline-math` never produces a label graph, and its output is
not a maths result.

The two tracks meet in M5.2: a region classified as maths goes to M8, a
text line goes to the line recogniser, where `auto` keeps inline numbers
and symbols readable.

### 7. Training data

- `inksynth numeric-texts` generates, deterministically and under the
  repository MIT licence, numeric and mixed prompts: integers, French and
  English decimals, dates, times, prices with `€`, fictional phone numbers,
  percentages, units, ordinals (`1er`, `2e`, `1st`), codes and inline
  expressions, alone or in short sentences. It writes
  `data/texts-numeric.toml` (training) and `data/texts-numeric-eval.toml`
  (evaluation only), disjoint after normalisation from each other and from
  `data/texts.toml`.
- Prompts with a scalar the pinned engine cannot write (`² ³ ± ÷ ≤ ≥ ⩽ ⩾ µ`)
  go to `data/texts/numeric-pending.txt` and wait for engine support,
  to be requested from `inkcommons-cursive` (M2.7d).
- The alphabet gains `* < = > ^ × °` in M2.7b. The output layer grows from
  126 to 133 classes. Because classes are sorted by code point, existing
  rows move: a warm start copies the recurrent layers and each existing
  head row **by scalar**, and initialises new rows with zero weights and a
  bias below every existing one, so the warm-started model reads exactly
  like its base until training updates the new rows. Shapes written the
  same way share one class: `⩽ ⩾ −` fold to `≤ ≥ -` in training targets.
- [`ml/recipes/m2.7b.toml`](../../ml/recipes/m2.7b.toml) fixes the mix: 75%
  prose replay and 25% numeric and mixed prompts per epoch, with release
  gates on digit CER and on prose regression.

## Consequences

- Editors can constrain a field (`number`, `alphanumeric`) and get only
  valid scalars, even from today's model. Mask quality is bounded by the
  optical model: the M2.7 baseline shows the preview still misreads most
  digits in `number`.
- `auto` stops penalising digits through the prose LM. Prose readings are
  unchanged on the synthetic check; readings with digits can change.
- No shared contract changes. Recording the type in stored results waits
  for M2.7c.
- M2.7b needs new training code (two-corpus mixing, alphabet extension
  with a by-scalar warm start) and a run scheduled after M2.6b.
- Superscripts and comparison signs need engine work before they can be
  trained.
