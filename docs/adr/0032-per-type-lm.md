# 0032 · A maths LM for `inline-math` and `alphanumeric`

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-18
- Task: M2.7g
- Amends: [ADR 0026](0026-output-types.md) §2 and [ADR 0031](0031-symbol-lm-for-types-without-words.md) §1

## Context

[ADR 0031](0031-symbol-lm-for-types-without-words.md) kept every type
without words on "no LM". A maths character LM (`math-N.lm`, built from the
MIT numeric register) lowered `inline-math` and `alphanumeric` CER, but
it also made `number` worse by joining digit groups, and the M2.7f rule
allowed no regression on `number`. ADR 0031 §3 proposed a narrower option:
use the maths LM per type, keep `number` without an LM, and decide with a
new rule frozen on a fresh evaluation seed.

## Decision

### 1. The language resources of each output type

| Type | Language resources |
| --- | --- |
| `auto`, `text` | Lexicon and prose LM, as before |
| `inline-math` | The maths LM if the host loads one, else none |
| `alphanumeric` | The maths LM if the host loads one, else none |
| `number` | None, as before |

[M2.7g](../../eval/reports/m2.7g-per-type-lm.md) chose this with the rule
`ml/scripts/m27g_select.jl`, committed before any score. The data was
validation samples of a new evaluation seed (2718), read with the M2.7b preview:

- `inline-math` takes the setting with the lowest mean CER over the
  expression and inline-math views;
- `alphanumeric` takes the same setting only if it lowers its CER;
- `number` keeps no LM.

Both types chose order 5, weight 0.35, word bonus 0 and character bonus 0.5.
The LM scores every scalar with its own n-grams, without the numeric class
of ADR 0026 §3. On test, expression CER fell from 6.09% to 4.29%, inline-math
CER from 1.70% to 1.11% and alphanumeric CER from 0.54% to 0.41%. `number`
does not change.

### 2. Shipping

- The maths LM is an optional bundle file, `lm/math-5.lm`
  (2,810,225 bytes, SHA-256
  `4d4607c26bf40c029b440164eb86262c3db4a579b1a44d5a71d0f914df3fa25d`),
  with its construction manifest. It is MIT, like the register it is built
  from. Publishing it needs the maintainer's approval. Until then, hosts
  have no file to load and nothing changes.
- The WebAssembly wrapper takes it as `createRecognizer(wasm, { …, mathLm })`.
  The `load` export gains a fourth length, `mathLmLen`, and the bytes go
  between the lexicon and the prose LM. A host that passes three lengths
  gets 0, so older wrappers keep working.
- With `mathLm`, `inline-math` and `alphanumeric` default to beam 16,
  `lmOrder` 5, `lmWeight` 0.35, `wordBonus` 0 and `charBonus` 0.5.
  The options override these values as they do for the prose LM, and
  `greedy` is rejected as with any LM.
- `auto`, `text` and `number` read exactly as before, with or without the
  file.

### 3. Contracts

Result v1, the InkML profile and the model format do not change. The load
ABI change is backwards compatible and documented in the package README.

## Consequences

- Hosts that want better formulas and codes download one more file:
  2.8 MB (1.2 MB gzip). Loading it adds about 16.6 MB of WebAssembly memory
  and about 0.1 s of load time.
- `alphanumeric` cannot write `+`, so an `x + 1` written in that field may
  now read `271` instead of `xt1`. Neither reading is right, and the field
  type is the wrong one for a formula.
- The LM was trained on prompts that write numbers without group spaces.
  A version trained with grouped numbers might serve `number` too, under a
  new rule.
