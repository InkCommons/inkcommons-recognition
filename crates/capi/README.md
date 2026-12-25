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
| `inkcommons_recognize_text` | `{version, ink, language, maxCandidates, markOrder, outputType, greedy, beamWidth, lmOrder, lmWeight, wordBonus, charBonus, tta}` | [Recognition result v1](../../docs/spec/recognition-result.md) |
| `inkcommons_recognize_math` | `{version, ink, maxCandidates, prior, systems}` | [Maths result v1](../../docs/spec/math-result.md), or with `"systems": true` a [maths system result v1](../../docs/spec/math-system.md) for a braced system |
| `inkcommons_analyze_page` | `{version, ink, ruling}` | Page layout: `{lines, drawings, math, unresolved, overflow}` |
| `inkcommons_synthesize` | `{version, text, hand or profile, seed, language, lineWidth, lineSpacing}` | `{version, inkml, lines}`: synthetic ink as one [InkML profile v1](../../docs/spec/inkml-profile.md) document |
| `inkcommons_compare_gesture` | `{version, ink, text, hand, seed, spans, settings}` | [Gesture report v5](../../docs/spec/gesture-report.md) |
| `inkcommons_style_profile` | `{version, samples, created, seed, bootstrap, files}` | `{version, profile, alignment}`: an individual [style profile v1](../../schema/style-profile.v1.json) |
| `inkcommons_style_population` | `{version, profiles, created, compare}` | `{version, population, writers, export, comparisons}` |

`ink` is either `{"flat": {x, y, t, pressure, offsets}}` (the flat channels
of the WebAssembly wrapper: `offsets` starts at 0 and ends at the point
count; `t` and `pressure` are optional, with null for missing samples) or
`{"inkml": "<ink>...</ink>"}` (the generic reader of `crates/inkml`). Only
`version` and `ink` are required. Stroke indices in every result are
zero-based and refer to the request's strokes.

Text settings and their defaults are those of the WebAssembly wrapper: with
an LM for the request's `language`, beam 4, LM order 4, weight 0.35, word
bonus 1.5 and character bonus 1.0; `inline-math` and `alphanumeric` use the
maths LM if one is loaded. `tta: {"variants": 3}` or `{"variants": 5}` pools 3 or
5 readings of the line (test-time augmentation, about 3 or 5 times the
time of a plain reading; off when absent or `{"variants": 1}`), exactly as
`inkrec batch --tta 3` or `--tta 5` ([ADR 0051](../../docs/adr/0051-final-reading-tta.md)).
Maths requests read 1 to 16 candidates (5 by
default) and use the LaTeX prior when one is loaded, unless `"prior": false`.
With `"systems": true`, a tall left brace and two to six complete equations
give a maths system result (`"kind": "math-system"`, [ADR 0050](../../docs/adr/0050-math-systems.md),
proposed); other ink gives the usual maths result.

## Synthesis

`inkcommons_synthesize` writes `text` with a hand of the Cursive engine
(`hand` is its engine name: `connected`, `everyday`, `anglaise`, `ronde`,
`manuscript`, `ecole`, `anglaise-1900`, `traditionnelle`, `eduscol-2013-a`
or `eduscol-2013-b`) and `seed`. It needs no engine and no model: pass a
null engine. It was added to ABI version 1 after the other functions, so
hosts look its symbol up before use ([ADR 0046](../../docs/adr/0046-synthesis-in-the-c-interface.md)).

Any text length: the text is wrapped into page lines like the style
preview of `crates/inbox`: newlines kept, lines wrapped at word boundaries
to `lineWidth` characters (60 by default, at most 128, the engine's limit
per call), a longer word cut. Line `i` is laid out with seed `seed + i`;
lines are stacked downwards at `lineSpacing` x-heights (4 by default),
600 ms apart. The whole page is exported once by the engine's InkML writer:
the truth is the wrapped text with lines joined by `\n`, every inked letter
has a truth span, and strokes keep the hand's writing order. `lines` lists
the page lines, blank lines included. One line gives exactly the engine's
own `export_inkml` output.

```sh
cargo run -p inkcommons-capi --example synthesize -- "Bonjour" ecole 7 fr
```

## Gesture comparison

`inkcommons_compare_gesture` compares one line of ink with the seeded
layout of a Cursive hand and returns the per-letter
[gesture report v5](../../docs/spec/gesture-report.md) of `crates/gesture`
(ADR 0014): stroke count, order and direction, pen lifts, proportions,
slant and shape distance, with findings, severities and abstentions.
`text`, `hand` (engine name) and `seed` (of the reference layout) are
required; `settings` takes the writer and mark settings of the report
(`{"marks": {...}, "writer": {...}}`, omitted fields resolved for the
hand).

- With `spans` (v1 spans, such as the truth spans of an InkML profile), the
  links are trusted after the structural checks, as `compare` does. The
  engine may be null.
- Without `spans`, the text is aligned to the ink with the shared
  `text_align` of the recogniser and the engine's text model, then checked
  for weak emissions, unconfirmed marks and unstable boundaries, as
  `compare_text` does. The engine must have a text model.

The function was added to ABI version 1 after the first ones, so hosts
look its symbol up before use ([ADR 0047](../../docs/adr/0047-gesture-comparison-in-the-c-interface.md)).
The report equals the `gesture` example of `crates/gesture` (`truth` and
`align MODEL_DIR TEXT` modes), its native reference; `perturbations`
writes the controlled perturbations of its tests as InkML:

```sh
cargo run -p inkcommons-gesture --example perturbations -- target/perturbations
cargo run -p inkcommons-gesture --features serde --example gesture -- \
  target/perturbations/t-reversed-bar.inkml ecole truth
```

## Style profiles

The style profiles of `crates/graphometry`
([ADR 0043](../../docs/adr/0043-graphometry.md)) pass through as JSON, so
the measures, the population rules and the fit stay in that crate
([ADR 0048](../../docs/adr/0048-style-profiles-in-the-c-interface.md)).
Both functions were added to ABI version 1 after the first ones.

- `inkcommons_style_profile` builds one writer's individual profile.
  `samples` is 1 to 10 000 lines `{ink, text, language}`; each line is
  aligned to its text with `align::align` and the engine's text model
  (which must be loaded), then measured by `profile::build`. `created` is
  the month `YYYY-MM`; `seed` (1) and `bootstrap` (200) are those of the
  profile options, `files` the input count (the sample count by default).
  `alignment` counts the outcomes: `ctc`, `stroke-gaps`, `failed`,
  `low_confidence`. The profile is personal data: hosts keep it local.
- `inkcommons_style_population` pools individual profiles with
  `population::pool` (no engine). `writers` counts the writers per
  element. `export` is the publishable aggregate, or null below 5 writers;
  elements with fewer writers keep only their status. Each profile of
  `compare` gets, per measure path, `{value, z, percentile}` against the
  pooled writers (`z` is null when the spread is zero).
- `inkcommons_synthesize` takes `profile` (an individual or population
  profile v1) in place of `hand`: lines are written by the fit of
  `graphometry::engine`, with the profile's line spacing when it has one.
  The InkML hand annotation is `style-profile`.

The `style` example is the native reference of host parity tests:

```sh
cargo run --release -p inkcommons-capi --example style -- profile MODEL_DIR 2026-12 a.inkml b.inkml
cargo run --release -p inkcommons-capi --example style -- population 2026-12 p1.json p2.json --compare p6.json
cargo run --release -p inkcommons-capi --example style -- synthesize p1.json 7 "bonjour"
```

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
