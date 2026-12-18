# Recognition debug object v1

A diagnostic companion to a [result v1](recognition-result.md), returned
only on request (`debug: true`). Decided in [ADR 0029](../adr/0029-recognition-debug-output.md).
It is **not a shared contract**: do not store it with annotations, and
check `version` before reading it. TypeScript types:
[`recognizer.d.mts`](../../crates/wasm/js/recognizer.d.mts) (`RecognitionDebug`).
Rust types: `inkcommons_recognizer::debug`.

Conventions:

- Stroke and point indices are zero-based and refer to the **original**
  ink, even when delayed marks were reordered. Ranges are half-open.
- Log scores are natural logarithms. Probabilities and normalised
  coordinates are rounded to 1e-4.
- Normalised coordinates have y down and unit line height (see
  `preprocess.transform`).

## Fields

| Field | Content |
| --- | --- |
| `version` | `1` |
| `model` | `id`, `version`; `classes` (encoder columns including the blank), `blank` (its column), `alphabet` (scalar per column, `null` for the blank) |
| `request` | Settings actually used: `language`, `decoder` (`greedy` or `beam`), `outputType`, `allowed` (columns the output type allows, i.e. the class mask; the blank is always allowed), `markOrder`, `maxCandidates`, `beamWidth`, `lexicon` and `lm` (whether used), `lmOrder` (`null` without an LM or for all orders), `lmWeight`, `wordBonus`, `charBonus`, `numericLogProb`, `unknownWordPenalty` |
| `marks` | `mode`; `hosts` (per stroke, the host of a detected delayed mark or `null`); `moved` (those strokes); `reordered` (whether recognition order differs from writing order); `order` (recognition order as `{stroke, start, end}` pieces of original strokes). The writing order is every stroke in index order |
| `preprocess` | `step`; `transform`; `x`, `y` (normalised resampled points, one per frame); `starts` (indices of points that begin a stroke or piece); `source` (original `[stroke, point]` of each point); `estimate` |
| `frames` | `count`; `topK`; `blank` (blank probability per frame); `classes`, `probs` (frame-major, `count × topK`: the most likely non-blank columns, best first, **before** the class mask); `samples` (original `[stroke, start, end)` per frame) |
| `alignment` | Best candidate only, or `null` without a candidate: `text`, and per scalar `char`, `frames` (`{start, end}` run of the winning Viterbi path), `ink` (points sampled by those frames, equal to the result v1 span), `extent` (dense ranges from forced alignment: blank gaps split between neighbours, delayed marks attached to their letter) |
| `candidates` | Per result candidate, same order: `text`, `score` (the v1 confidence), `optical`, `language`, `total` |
| `timings` | Added by the JavaScript wrapper: milliseconds for `request` (parsing and checks), `marks`, `preprocess`, `encode`, `decode`, `report` (debug-only work), `serialize` and `total` |

### Frames and samples

The encoder emits one frame per resampled point, so frame `t` is point `t`
of `preprocess`. `frames.samples[t]` runs from the original point behind
frame `t` to the one behind frame `t + 1` on the same piece (at least one
point). Two frames can share a point where resampling interpolated between
far-apart samples; every original point is behind at least one frame.

To find what a frame shows, compare `blank[t]` with `probs[t·topK]`. Columns
absent from `request.allowed` could not be emitted under the output type.

### Score terms

`optical` is the CTC log likelihood of the text under the class mask,
summed over every alignment, as the beam rescores its final prefixes.
`language` holds weighted terms:

| Term | Meaning |
| --- | --- |
| `lm` | `lmWeight` × character LM log probabilities, except numeric-class scalars |
| `numeric` | `lmWeight` × `numericLogProb` per numeric-class scalar ([ADR 0026](../adr/0026-output-types.md) §3) |
| `wordBonus` | `wordBonus` × non-whitespace runs |
| `charBonus` | `charBonus` × scalars |
| `lexicon` | Unknown word penalties, zero or negative |
| `words`, `chars`, `numericChars` | Counts |

`total = optical + lm + numeric + wordBonus + charBonus + lexicon`. With
beam decoding, the result v1 scores are the softmax of `total` over the
returned candidates. Greedy decoding returns one candidate with score 1;
its `optical` is still the summed CTC likelihood.

### Transform and estimates

`transform` maps input coordinates `(x, y)` to normalised ones:

1. `x −= origin[0]`, `y −= origin[1]` (the first point of the line);
2. `y −= baseline · x`, then `x −= slant · y` (model metadata, zero for
   the published models);
3. `x' = (x − left) / scale`, `y' = (y − top) / scale`.

Invert the steps to draw normalised geometry over the original ink.
`estimate` gives, in normalised coordinates, a baseline
`y = baseline[0] + baseline[1] · x` fitted to the lowest points of the
strokes (descenders excluded), the `xHeight` (median height above it of the local
tops of the strokes, so ascenders and capitals raise it) and `slantDegrees` (mean lean
of steep segments from the vertical, positive to the right). They are
rough display estimates: **the model does not use them**.
