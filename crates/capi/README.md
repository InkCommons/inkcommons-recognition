# C interface for native hosts

`inkcommons-capi` builds the shared library `inkcommons`
(`libinkcommons.so`, `libinkcommons.dylib` or `inkcommons.dll`) for native
hosts such as the Julia package InkCommons.jl. The functions are in
[inkcommons.h](inkcommons.h) and the decision in
[ADR 0045](../../docs/adr/0045-native-c-interface.md).

```sh
cargo build --locked --release -p inkcommons-capi
cargo test --locked -p inkcommons-capi
```

The CI workflow `C interface` uploads the library for five targets as
workflow artifacts. No release is published yet.

## Calls

Every request and reply is UTF-8 JSON. Each request has `"version": 1`.
On success a call returns `INKCOMMONS_OK` and the result JSON; otherwise it
returns another status and `{"error": "message"}`. Release every reply with
`inkcommons_reply_free(reply, reply_len)` and every engine with
`inkcommons_engine_free(engine)`. An engine is immutable after loading, so
threads may share it.

| Function | Request | Reply |
| --- | --- | --- |
| `inkcommons_engine_load` | Model files, below | `{version, text, math}`: what was loaded |
| `inkcommons_recognize_text` | `{version, ink, language, maxCandidates, markOrder, outputType, greedy, beamWidth, lmOrder, lmWeight, wordBonus, charBonus}` | [Recognition result v1](../../docs/spec/recognition-result.md) |
| `inkcommons_recognize_math` | `{version, ink, maxCandidates, prior}` | [Maths result v1](../../docs/spec/math-result.md) |
| `inkcommons_analyze_page` | `{version, ink, ruling}` | Page layout: `{lines, drawings, math, unresolved, overflow}` |

`ink` is either `{"flat": {x, y, t, pressure, offsets}}` (the flat channels
of the WebAssembly wrapper: `offsets` starts at 0 and ends at the point
count; `t` and `pressure` are optional, with null for missing samples) or
`{"inkml": "<ink>...</ink>"}` (the generic reader of `crates/inkml`). Only
`version` and `ink` are required. Stroke indices in every result are
zero-based and refer to the request's strokes.

Text settings and their defaults are those of the WebAssembly wrapper: with
an LM for the request's `language`, beam 4, LM order 4, weight 0.35, word
bonus 1.5 and character bonus 1.0; `inline-math` and `alphanumeric` use the
maths LM if one is loaded. Maths requests read 1 to 16 candidates (5 by
default) and use the LaTeX prior when one is loaded, unless `"prior": false`.

## Model files

```json
{
  "version": 1,
  "text": {
    "weights": "model.safetensors",
    "alphabet": "model.alphabet.txt",
    "lexicon": null,
    "lm": {"fr": "lm/fr-4.lm", "en": "lm/en-4.lm"},
    "mathLm": "lm/math-5.lm"
  },
  "math": {
    "pairs": "math/pairs.safetensors",
    "pairsAlphabet": "math/pairs.alphabet.txt",
    "context": "math/context.safetensors",
    "contextAlphabet": "math/context.alphabet.txt",
    "id": "inkcommons-math-stroke-model",
    "modelVersion": "m8.16-2026-12-24",
    "prior": "math/latex-prior.tsv",
    "priorWeight": 0.25
  }
}
```

`text` and `math` are each optional, but at least one is required. The
library reads these local paths once and never opens a network
connection. The host fetches the files, for example from the Hub at a
pinned revision, and checks their SHA-256.

## Reference readings

`inkrec recognize` (text) and `inkrec math-read` (maths) call the same Rust
functions with the same defaults, so hosts compare their results with these
commands:

```sh
inkrec recognize model.safetensors word.inkml fr --lm lm/fr-4.lm 0.35 1.5 1.0
inkrec math-read math math formula.inkml --candidates 5 --prior math/latex-prior.tsv 0.25 \
    --model inkcommons-math-stroke-model m8.16-2026-12-24
```
