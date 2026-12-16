# Recognition result v1

A result describes one recognition of an ordered ink sample. Store it separately
from the original ink. A caller can replace or discard a result without changing
any trace. [ADR 0003](../adr/0003-recognition-result-v1.md) records the decisions.

The [JSON Schema](../../schema/recognition-result.v1.json) uses draft 2020-12.
Encode a single UTF-8 JSON object. All fields below are required, including empty
arrays. Each key occurs once. Additional keys and null values are invalid.

## Snapshot

| Field | Type | Meaning |
| --- | --- | --- |
| `version` | integer | Exactly `1`, the result contract version. |
| `partial` | boolean | `true` for a provisional reading, `false` for a final reading. |
| `language` | string | Well-formed BCP 47 decoding language shared by all candidates, such as `fr-FR` or `en`. Use `und` when undetermined. Compare tags case-insensitively. |
| `model.id` | string | Stable identifier for the producing model or backend. Prefer a namespaced name such as `example/cursive`. |
| `model.version` | string | Opaque revision of that model or backend, such as a release or checkpoint hash. Use `unknown` when unavailable. |
| `candidates` | array of candidates | Best reading first. An empty array means no reading. Recognition errors travel separately. |

Both model strings must contain a non-whitespace character. Compare the pair
exactly. Change the revision when the weights or decoder change. An unknown
revision cannot establish that two runs used identical models.

The caller associates each snapshot with a request and its exact input revision.
For incremental recognition, deliver snapshots in order. Each replaces the
entire previous result for that request, including its text, scores and spans.
No prefix is guaranteed stable. A final snapshot ends the request. Discard
stale updates and start a new request for edits to finalised ink. Request IDs
and update sequencing belong to the caller.

## Candidates

| Field | Type | Meaning |
| --- | --- | --- |
| `text` | string | Non-empty transcription in logical reading order. Preserve whitespace and the exact Unicode scalar sequence. |
| `score` | number | Finite, unitless confidence in the closed interval [0, 1]. Higher is better. |
| `spans` | array of spans | Alignment for this text only. Use `[]` when unavailable. |

Scores must be non-increasing. Array order resolves ties. Compare scores only
within one snapshot. They need no calibration and need not sum to one. The
bounded scale gives editors a common display range and keeps decoder-specific
log probabilities, including negative infinity, out of JSON.

## Spans and source ink

All indices are unsigned 32-bit integers counted from zero. All ranges are
half-open `[start, end)`, with the first element included and the end excluded.

| Field | Type | Meaning |
| --- | --- | --- |
| `kind` | string | `word` for a word as segmented by the recogniser or `character` for exactly one Unicode scalar value. |
| `chars` | object | `start` and `end` in the candidate's text, with `0 ≤ start < end ≤ scalar count`. |
| `ink` | array of ink ranges | One or more source ranges contributing to this span. |
| `ink[].stroke` | integer | Index of a single stroke in the original input, strictly less than the stroke count. |
| `ink[].start`, `ink[].end` | integers | Point offsets within that stroke, with `0 ≤ start < end ≤ point count`. |

Use Rust `text.chars()` or JavaScript `Array.from(text)` to count scalars.
In `hi 𝓐`, the final letter occupies `[3, 4)` even though it takes two UTF-16
code units. A decomposed `e` followed by U+0301 occupies two scalars, while
precomposed `é` occupies one. Normalising or editing text invalidates its offsets.

Spans can overlap and leave gaps. A word and its characters can share ink.
A space can lack an alignment. Each ink range selects part or all of one
stroke. Represent several strokes with one entry per contributing segment.
A dot at point zero alone uses `[0, 1)`. The order of spans and ink ranges
carries no ranking. Delayed accents can follow the rest of a word in the ink.

### Editor mapping

The editor [detects InkML](https://github.com/InkCommons/inkcommons-core/blob/e2e427b206c3d31318462b57dd0cb50ede5c1b3d/src/editor/core/format.ts)
and [writes one trace per non-empty freehand shape](https://github.com/InkCommons/inkcommons-core/blob/e2e427b206c3d31318462b57dd0cb50ede5c1b3d/src/editor/draw/inkml.ts)
in drawing order. For this output, use trace order and the original sample
order within each trace. Both full and compact output work without trace IDs,
timestamps or pressure. Shape indices can differ from trace indices.

Always map preprocessed points back to the original input before reporting a
range. For a selection, filtered import or reordered input, keep an explicit
mapping back to the source traces and samples. If the mapping is lost, discard
the affected alignment. Never rewrite traces to make a result fit. The
[InkML profile](inkml-profile.md) defines how to persist the association.

## Validation and evolution

Validate the shape against the schema, then check BCP 47 syntax, score order,
range relationships and bounds. The schema only screens the shape of language
subtags and cannot compare fields or inspect the input. Emit integer fields as
decimal integers without fractions or exponents.

In [Rust](../../crates/recognizer/src/result.rs), the optional `serde` feature
checks `Recognition::validate()` when reading and writing a snapshot. Call
`validate_for(&ink)` before using its links. It also checks stroke and point
bounds. The [Julia types](../../ml/src/result.jl) keep the same offsets and
spell the exclusive end `stop`.

Reject unsupported versions. Keep the ink and any uninterpreted annotation
intact. Changing the contract requires an ADR, a new version and matching
updates to the schema, examples and language bindings.

## Examples

- [French final result](../../schema/examples/recognition-result.fr.json) ranks
  two readings. The first uses a 12-point cursive stroke and three two-point
  strokes for the accents and crossbar.
- [English partial result](../../schema/examples/recognition-result.partial.json)
  aligns two strokes of nine and five points, leaving the space unaligned.
