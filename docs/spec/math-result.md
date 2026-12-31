# Maths result v1

- Status: accepted, see [ADR 0023](../adr/0023-math-result-v1.md)
- Task: [M8.2 · #104](https://github.com/InkCommons/inkcommons-recognition/issues/104)
- Schemas: [`math-result.v1.json`](../../schema/math-result.v1.json) and
  [`inkml-math-annotation.v1.json`](../../schema/inkml-math-annotation.v1.json),
  with [examples](../../schema/examples/)
- Implementations: Rust `inkcommons_recognizer::math` (types and validation)
  and `inkcommons_math::mathml` (reference MathML writer), Julia
  `ml/src/math_result.jl`

A maths result describes one recognition of one maths region: the strokes
that page analysis or the user selected as a formula. It is stored next to
the ink, never in it. It can be replaced or discarded without changing a
trace. This contract is shared with `inkcommons-core`.

It reuses the conventions of [result v1](recognition-result.md): snapshots,
`partial`, `model`, scores in [0, 1], zero-based half-open ranges, unsigned
32-bit indices and the `ink` range object. Symbols and relations follow the
[maths vocabulary v1](math-vocabulary.md).

## Snapshot

Encode one UTF-8 JSON object. Every field is required, including empty
arrays. Additional keys and null values are invalid.

| Field | Type | Meaning |
| --- | --- | --- |
| `kind` | string | Exactly `math`. Distinguishes this contract from text results. |
| `version` | integer | Exactly `1`. |
| `vocabulary` | string | `inkcommons-math/1` or `inkcommons-math/2` ([ADR 0039](../adr/0039-math-vocabulary-v2.md)), the vocabulary of the model's symbol labels. Every label is in it. A v1 result is also valid as v2. |
| `partial` | boolean | As in result v1. A later snapshot replaces the whole previous one. |
| `model.id`, `model.version` | strings | As in result v1. |
| `candidates` | array | Best hypothesis first. Empty means no reading. |

Stroke indices refer to the input of the request: the region's strokes in
the order the host supplied them. The host keeps the mapping to page
ordinals or trace identifiers, as it does for text lines.

## Candidates

| Field | Type | Meaning |
| --- | --- | --- |
| `score` | number | Confidence in [0, 1]. Non-increasing across candidates. |
| `symbols` | array of symbols | At least one. Their order is the canonical reading order. |
| `relations` | array of relations | Exactly `symbols.length - 1` entries forming the layout tree. |
| `latex` | string | Canonical LaTeX of the layout, as defined by the vocabulary. |
| `mathml` | string | Presentation MathML of the layout, as defined below. |
| `unassigned` | array of ink ranges | Ink that no symbol explains. Empty when every point belongs to a symbol. |

### Symbols

| Field | Type | Meaning |
| --- | --- | --- |
| `label` | string | Canonical token from the vocabulary, such as `x`, `-` (also the fraction bar), `\sqrt` or `\alpha`. |
| `score` | number | Confidence of this label for this ink, in [0, 1]. |
| `ink` | array of ink ranges | At least one. Same object as result v1: `stroke`, `start`, `end`. |
| `alternatives` | array | Other labels for the same ink, best first, each `{ "label", "score" }` with a score not above the symbol's. Can be empty. |

`alternatives` lets an editor offer a per-symbol correction (`x` or `\times`,
`1` or `l`) without asking for a new recognition. Choosing an alternative
changes one label. The editor then rebuilds `latex` and `mathml` with the
rules below, or requests a new snapshot.

### Relations

| Field | Type | Meaning |
| --- | --- | --- |
| `parent`, `child` | integers | Indices into `symbols`. |
| `relation` | string | `Right`, `Sup`, `Sub`, `Above`, `Below` or `Inside`. |

Relations use the canonical placement of the vocabulary: limits of `\sum`,
`\prod` and `\lim` are `Above` and `Below`, those of `\int` are `Sup` and
`Sub`. Symbols are listed in canonical reading order, so the first symbol is
the root. A recogniser normalises its graph before writing it.

## Validation

Validate the shape against the schema, then check:

1. every label is in the vocabulary named by `vocabulary`;
2. scores are in [0, 1], candidates are non-increasing, alternatives are
   non-increasing and not above their symbol's score, and an alternative
   label differs from the symbol's label and from the other alternatives;
3. symbols and relations form a valid label graph in canonical order
   ([rules](math-vocabulary.md#valid-label-graphs));
4. `latex` equals the canonical LaTeX of that graph, and `mathml` equals its
   MathML;
5. ink ranges are within the input's strokes and points, and within one
   candidate no point belongs to two symbols, or to a symbol and
   `unassigned`.

Check 5 needs the input ink. Symbols may share a stroke through disjoint
point ranges (a cursive `sin` joined to its argument), even though
ground-truth label graphs assign whole strokes.

Points that are neither in a symbol nor in `unassigned` are allowed only in
a partial snapshot: a final snapshot accounts for every input point. This
keeps the ink-first rule visible: a recogniser that cannot explain a stroke
says so instead of dropping it.

## MathML

`mathml` is one `math` element in the MathML namespace, without white space
between elements, built from the layout tree:

| Layout | MathML |
| --- | --- |
| Formula | `<math xmlns="http://www.w3.org/1998/Math/MathML">` with the row's elements as children |
| Digit | `<mn>` |
| Latin or Greek letter, function name, `\lim`, `\infty` | `<mi>` with the symbol's Unicode text (`sin`, `lim`, `∞`) |
| Operator, relation, delimiter, punctuation, `\sum`, `\prod`, `\int` | `<mo>` with the symbol's Unicode text |
| Argument row of one element | that element |
| Argument row of several elements | `<mrow>` around them |
| Fraction | `<mfrac>` numerator, denominator |
| `\sqrt` without index | `<msqrt>` around the radicand's elements |
| `\sqrt` with index | `<mroot>` radicand, index |
| Corner scripts | `<msub>`, `<msup>` or `<msubsup>` base, sub, sup |
| Limits of `\sum`, `\prod`, `\lim` | `<munder>`, `<mover>` or `<munderover>` base, under, over |
| A root with scripts | the `msqrt` or `mroot` element is the script base |

Every element that stands for a symbol carries `data-symbol` with the
symbol's index: token elements, `mfrac` for its bar and `msqrt` or `mroot`
for the root sign. An editor can then highlight the strokes of a symbol
from the rendered formula and the reverse. Escape `<`, `>` and `&` in text.
The elements belong to [MathML Core](https://www.w3.org/TR/mathml-core/),
which current browsers render without a library. The reference writers are
`LabelGraph::canonical_latex` and `LabelGraph::mathml` in `crates/math`. The
Julia writers reproduce them on every layout of
[`eval/fixtures/math-layouts.json`](../../eval/fixtures/math-layouts.json).

Example for `x ^ { 2 } + 1`:

```xml
<math xmlns="http://www.w3.org/1998/Math/MathML"><msup><mi data-symbol="0">x</mi><mn data-symbol="1">2</mn></msup><mo data-symbol="2">+</mo><mn data-symbol="3">1</mn></math>
```

## Example

`x² + 1` written with four strokes and a stray dot. The second hypothesis
reads the `+` as `t`.

```json
{
  "kind": "math", "version": 1, "vocabulary": "inkcommons-math/1",
  "partial": false,
  "model": {"id": "inkcommons/math-structural", "version": "0.1.0"},
  "candidates": [
    {
      "score": 0.82,
      "symbols": [
        {"label": "x", "score": 0.95, "ink": [{"stroke": 0, "start": 0, "end": 14}], "alternatives": [{"label": "\\times", "score": 0.03}]},
        {"label": "2", "score": 0.9, "ink": [{"stroke": 1, "start": 0, "end": 9}], "alternatives": []},
        {"label": "+", "score": 0.7, "ink": [{"stroke": 2, "start": 0, "end": 4}, {"stroke": 3, "start": 0, "end": 4}], "alternatives": [{"label": "t", "score": 0.2}]},
        {"label": "1", "score": 0.93, "ink": [{"stroke": 4, "start": 0, "end": 5}], "alternatives": [{"label": "|", "score": 0.05}]}
      ],
      "relations": [
        {"parent": 0, "child": 1, "relation": "Sup"},
        {"parent": 0, "child": 2, "relation": "Right"},
        {"parent": 2, "child": 3, "relation": "Right"}
      ],
      "latex": "x ^ { 2 } + 1",
      "mathml": "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><msup><mi data-symbol=\"0\">x</mi><mn data-symbol=\"1\">2</mn></msup><mo data-symbol=\"2\">+</mo><mn data-symbol=\"3\">1</mn></math>",
      "unassigned": [{"stroke": 5, "start": 0, "end": 1}]
    },
    {
      "score": 0.11,
      "symbols": [
        {"label": "x", "score": 0.95, "ink": [{"stroke": 0, "start": 0, "end": 14}], "alternatives": []},
        {"label": "2", "score": 0.9, "ink": [{"stroke": 1, "start": 0, "end": 9}], "alternatives": []},
        {"label": "t", "score": 0.2, "ink": [{"stroke": 2, "start": 0, "end": 4}, {"stroke": 3, "start": 0, "end": 4}], "alternatives": []},
        {"label": "1", "score": 0.93, "ink": [{"stroke": 4, "start": 0, "end": 5}], "alternatives": []}
      ],
      "relations": [
        {"parent": 0, "child": 1, "relation": "Sup"},
        {"parent": 0, "child": 2, "relation": "Right"},
        {"parent": 2, "child": 3, "relation": "Right"}
      ],
      "latex": "x ^ { 2 } t 1",
      "mathml": "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><msup><mi data-symbol=\"0\">x</mi><mn data-symbol=\"1\">2</mn></msup><mi data-symbol=\"2\">t</mi><mn data-symbol=\"3\">1</mn></math>",
      "unassigned": [{"stroke": 5, "start": 0, "end": 1}]
    }
  ]
}
```

## InkML annotation

[Profile v1](inkml-profile.md) binds one whole-document text reading and
stays unchanged. Maths uses one more top-level annotation,
`type="inkcommons-math"` with `encoding="application/json"`, at most once
per document:

```json
{
  "version": 1,
  "regions": [
    {
      "strokes": [3, 4],
      "truth": {
        "symbols": [
          {"label": "x", "ink": [{"stroke": 0, "start": 0, "end": 14}]},
          {"label": "2", "ink": [{"stroke": 1, "start": 0, "end": 9}]}
        ],
        "relations": [{"parent": 0, "child": 1, "relation": "Sup"}],
        "latex": "x ^ { 2 }"
      },
      "result": null
    }
  ]
}
```

| Key | Meaning |
| --- | --- |
| `version` | Exactly `1`. |
| `regions` | Maths regions in any order. Regions do not share strokes. |
| `regions[].strokes` | Physical trace ordinals of the document, counted as in profile v1, in the order given to the recogniser. Non-empty, without repeats. |
| `regions[].truth` | `null`, or a reference label graph: `symbols` with `label` and `ink`, `relations` and canonical `latex`. It uses region-local stroke indices, follows the same graph rules as a candidate, and assigns every region stroke whole to exactly one symbol. |
| `regions[].result` | `null`, or one maths result snapshot as above, final only, with region-local stroke indices. |

Only `truth` and `result` may be `null`. Truth
and result never replace each other. Synthetic corpora (M8.5b) write
`truth`. Editors write `result`. When a stroke of the region changes or is
deleted, they discard both `result` and `truth`, which describe the old ink.
When strokes outside the region are added, removed or reordered, they
remap `strokes` so that it names the same traces. Readers that do not know
this annotation preserve it, as profile v1 already requires for unknown
annotations.

## Evolution

Changing a field, a validation rule or the MathML mapping requires an ADR
and version 2. Adding symbols to the vocabulary changes `vocabulary`, not
the result version: a reader rejects a vocabulary it does not know.

A semantic reading (Content MathML with OpenMath symbols, MathJSON) is
not part of this contract. It is task M8.13, as a separate document that
refers to a snapshot and a candidate, because it may abstain or give
several interpretations of one layout.

## inkcommons-core follow-up

Tracked in [inkcommons-core#10](https://github.com/InkCommons/inkcommons-core/issues/10).

After acceptance, an issue in `inkcommons-core` covers reading and writing
the `inkcommons-math` annotation, the recogniser interface for regions,
rendering `mathml` next to the ink, highlighting through `data-symbol`, and
per-symbol correction from `alternatives`.
