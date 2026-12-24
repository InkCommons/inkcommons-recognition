# 0031 · A character LM for output types without words

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-18
- Task: M2.7f
- Amends: [ADR 0026](0026-output-types.md) §2 (adds an option, keeps the default)
- Amended by: [ADR 0032](0032-per-type-lm.md) (the maths LM for `inline-math` and `alphanumeric`)

## Context

In the live demo, a maintainer wrote `x + 1`. The `auto` type read `x+1`, but `inline-math`
read `xt1` (0.733), with `x+1` third (0.105). `auto` gets it right because
its prose LM scores `+` as part of the numeric class (ADR 0026 §3) and
makes `xt` expensive. `inline-math`, `alphanumeric` and `number` drop every
LM (ADR 0026 §2), so the optical model alone picks `t`, and the `+` of
that writer looks like a `t`.

The obvious remedies are:

- (b) use the prose LM for these types, with the numeric class score, as
  `auto` does;
- (c) a small character n-gram LM trained on the generated numeric and mixed
  register (`data/texts-numeric.toml`, MIT), used only by
  these types;
- (d) (c) with a word or character bonus.

## Decision

### 1. The default stays: no LM for types without words

[M2.7f](../../eval/reports/m2.7f-inline-math-prior.md) compared these
options with the M2.7b candidate (the public preview checkpoint) on a 1,000-sample validation split
of the numeric evaluation register. The rule `ml/scripts/m27f_select.jl`
was committed before any score. It took the lowest mean CER over the
inline-math, operator and alphanumeric views, and allowed no regression on
`number`:

- every maths LM configuration (c, d) lowered the mean score, from 5.77%
  to 4.09% at best (order 5, weight 0.35, character bonus 0.5). Each one
  also made `number` worse, with 31 to 38 edits against 27, mostly by
  joining digit groups (`735 667` → `735667`, `557.1` → `5571`);
- the prose LM (b) did not change `number` but made the other views worse.

The rule therefore kept (a), no LM, and the test split agrees. The
WebAssembly defaults, the load ABI and the model bundle are unchanged. No
`lm/math-N.lm` file ships.

### 2. A decoder option for research

`BeamOptions::symbol_lm: Option<SymbolLm>` holds a character LM, its order
and weight, word and character bonuses, and a `numeric_class` switch. It
applies only to types without words. `auto` and `text` ignore it.
When `numeric_class` is false, the LM scores every scalar with its own
n-grams. It is `None` by default, and with `None` the decoder is byte for
byte the previous one. `inkrec batch` and `inkrec recognize` set it with
`--symbol-lm`, and `inkrec build-lm --merge NAME` builds one LM from every
source of a register.

`BeamOptions::numeric_class` (default true) can also turn off the numeric
class score of ADR 0026 §3 for experiments.

### 3. What would change the decision

The maths LM fixes the reported capture (`x+1` at 0.85) and five of the
seven `+` → `t` confusions in a synthetic probe. Its cost is confined to
`number`. Using it for `inline-math`, and possibly
`alphanumeric`, while `number` keeps no LM, is a different
hypothesis. It was formed after these scores were seen, so it needs its
own rule, frozen on fresh validation and test samples (a new evaluation
seed) before it can change a default. If adopted, it would ship as an
optional `lm/math-5.lm` file in the model bundle and a `mathLm` option of
`createRecognizer`, with a fourth load length. Hosts without the file would
keep today's behaviour.

## Consequences

- No change for hosts: the site and the Obsidian plugin need no new file or
  option.
- `inline-math` still reads some loosely written `+` signs as `t`. Writers
  can use `auto`, which reads `x + 1` correctly.
- The research option and tools stay in the tree so the follow-up in §3
  can run without new code.
