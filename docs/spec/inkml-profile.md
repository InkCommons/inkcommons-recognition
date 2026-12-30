# InkML annotation profile v1 and v2

One sample is one UTF-8 [W3C InkML](https://www.w3.org/TR/InkML/) document
with at least one physical trace. The profile describes the whole sample, and
in v2 also its annotated groups ([profile v2](#profile-v2-group-annotations)).
Keep the original XML. A recognition update changes only the profile annotation,
leaving traces, groups, channel data, brushes and other annotations intact.
[ADR 0006](../adr/0006-inkml-profile-v1.md) records the decision.
[ADR 0040](../adr/0040-writing-direction-annotation.md) adds the optional
`direction` annotation and the script subtag advice to v1, without changing
the JSON object or its version. Its point 3, group annotations, is profile v2.
Everything below applies to both versions unless a v2 section says otherwise.

## Example

Two traces form an `i`. The first has no ID. The second is a delayed dot.
Both the reference text and the top reading align to the same ink. The second
reading has no alignment.

```xml
<ink xmlns="http://www.w3.org/2003/InkML">
  <annotation type="truth">i</annotation>
  <annotation type="source">synthetic example</annotation>
  <annotation type="hand">example</annotation>
  <annotation type="seed">7</annotation>
  <annotation type="language">fr</annotation>
  <annotation type="direction">ltr</annotation>
  <annotation type="inkcommons-profile" encoding="application/json">
    {
      "version": 1,
      "traceIds": [null, "dot"],
      "truthSpans": [
        {"kind":"character","chars":{"start":0,"end":1},
         "ink":[{"stroke":0,"start":0,"end":2},{"stroke":1,"start":0,"end":1}]}
      ],
      "recognition": {
        "version": 1, "partial": false, "language": "fr-FR",
        "model": {"id":"example/cursive","version":"1.2.0"},
        "candidates": [
          {"text":"i","score":0.91,"spans":[
            {"kind":"character","chars":{"start":0,"end":1},
             "ink":[{"stroke":0,"start":0,"end":2},{"stroke":1,"start":0,"end":1}]}
          ]},
          {"text":"l","score":0.24,"spans":[]}
        ]
      }
    }
  </annotation>
  <traceGroup xml:id="letter">
    <trace>1 2, 1 4</trace>
    <trace xml:id="dot">1 0</trace>
  </traceGroup>
</ink>
```

## Document annotations

Use [InkML §6.3.1](https://www.w3.org/TR/InkML/#annotationElement)
`annotation` elements directly under `ink`, in the InkML namespace
`http://www.w3.org/2003/InkML`. Each type below occurs at most once.
Order is immaterial. In v1, nested annotations remain local to their group or
view, outside the profile. In v2, four types inside a `traceGroup` describe
that group ([profile v2](#profile-v2-group-annotations)). Other types and
foreign namespaces are outside the profile.

| `type` | Content |
| --- | --- |
| `truth` | Optional exact reference transcription in reading order. An empty element means an empty transcription. Absence means unlabelled. Never infer truth from a candidate. |
| `source` | Optional provenance, such as a generator or dataset identifier and revision. |
| `hand` | Optional synthetic hand preset or consented pseudonymous writer key. Avoid personal identifiers. |
| `seed` | Optional unsigned 64-bit generation seed in ASCII decimal, no sign, spaces or leading zeros except `0`. Preserve as text or BigInt in JavaScript. |
| `language` | Optional well-formed BCP 47 sample language. Use `und` for explicitly undetermined. Decoding language belongs to the result and can differ. Include a script subtag when the script is not implied by the language, or when the sample shows one of several scripts of that language: `zh-Hant-TW`, `ja-Hira`, `ko-Hang`. |
| `direction` | Optional writing direction of the sample, exactly one of the four tokens below. Absence means unspecified, never `ltr`. |
| `inkcommons-profile` | Required once, with `encoding="application/json"` and the JSON object below as character data. |

The `direction` value is one of these tokens, with no surrounding whitespace
and in lower case ([ADR 0040](../adr/0040-writing-direction-annotation.md)).
Any other value, or a second document-level `direction`, makes the profile
invalid.

| Token | Layout |
| --- | --- |
| `ltr` | Horizontal lines, left to right, lines top to bottom. |
| `rtl` | Horizontal lines, right to left, lines top to bottom. |
| `vertical-rl` | Upright cells top to bottom, columns right to left. |
| `vertical-lr` | Cells top to bottom, columns left to right (traditional Mongolian). |

`ltr` and `rtl` follow the HTML `dir` attribute; the vertical names follow
CSS `writing-mode`. Mixed-direction text keeps its base direction (`rtl` for
Persian with embedded digits). The direction describes the ink only: `truth`,
its spans and the recognition result stay in logical order, and stroke
ordinals do not change. A reader that ignores `direction` reads the same ink
and the same other annotations. Han characters and kana can be written in
either orientation, so record the direction rather than infer it from the
language. In v1, a `direction` inside a `traceGroup` remains a nested
annotation, outside the profile. In v2, it sets the direction of that group.

Use plain XML 1.0 character data for the first six values. Preserve whitespace
and Unicode scalar sequences after XML decoding. Escape `&` and `<`, avoid
literal `]]>`, and encode an intentional carriage return as `&#13;` to survive
XML line-end normalisation. Encode JSON first, then escape it for XML.
A file without the profile annotation remains ordinary InkML. A writer may
explicitly upgrade existing compatible plain annotations.

## Profile object

The JSON Schemas for [v1](../../schema/inkml-profile.v1.json) and
[v2](../../schema/inkml-profile.v2.json) require each of these four keys
exactly once. The two objects differ only by their version. Reject extra keys
and unsupported versions.

| Key | Meaning |
| --- | --- |
| `version` | Integer `1` or `2`. Profile and result versions evolve independently. |
| `traceIds` | `[]` for order alone, or the exact table described below. |
| `truthSpans` | Array of v1 spans in `truth`. Use `[]` when alignment is unknown or truth is absent. |
| `recognition` | `null` for no stored result, otherwise one complete [recognition result v1](recognition-result.md). An empty candidate array records a recogniser that returned no reading. |

Apply all result rules, including model identity, partial status, BCP 47
language, and candidates ordered by non-increasing finite scores in [0, 1].
Keep array order for ties. Each candidate has its own exact text and spans.
Both ground truth and candidates use zero-based, half-open unsigned 32-bit
ranges. `chars` counts Unicode scalars in that particular text. A `character`
covers one scalar, a `word` one or more. Gaps and overlap are allowed. Each
span has at least one non-empty ink range. Check all ends against the text
length or the referenced stroke's sample count.

## Resolving ink

1. Walk direct `trace` and `traceGroup` children of `ink` in document order,
   descending into groups in place. Each physical `trace` contributes one
   stroke, even a single dot. Count fragments independently. Group boundaries
   never reset the ordinal. Ignore definitions, embedded annotation XML and
   `traceView` references when counting. Never fetch external data.
2. Resolve `ink[].stroke` by that ordinal. `start` and `end` select original
   samples within the trace, before filtering or resampling. Use multiple
   entries for disjoint segments, crossbars and delayed marks. Map selections
   back to the full document before saving. Never drop a trace to fit a link.
3. When `traceIds` is non-empty, require one entry per trace. Each entry must
   equal its trace's raw `xml:id` string without a leading `#`, or be `null` if
   absent. XML IDs must be unique in the document. An ID lookup must lead to
   the same trace as the ordinal. Reject mismatches. Group IDs and unqualified
   `id` attributes cannot identify a stroke. Never assign IDs to existing ink.
4. An application may present a linked range on an identified trace as a
   [W3C traceView](https://www.w3.org/TR/InkML/#traceViewElement) with
   `traceDataRef="#dot"`, `from="1"`, `to="1"` for the dot above. Those indices
   are one-based and inclusive, so use `from = start + 1` and `to = end`.
   No views, regrouping or duplicate traces are needed for this profile.

The editor [detects InkML](https://github.com/InkCommons/inkcommons-core/blob/e2e427b206c3d31318462b57dd0cb50ede5c1b3d/src/editor/core/format.ts)
and [writes full or compact ink](https://github.com/InkCommons/inkcommons-core/blob/e2e427b206c3d31318462b57dd0cb50ede5c1b3d/src/editor/draw/inkml.ts)
with one ID-less trace per non-empty freehand shape. Use `traceIds: []`.
Brush and context IDs do not count. Drawing shape indices can differ from
stroke ordinals. Keep the XML separately when importing into a drawing model
that cannot carry annotations.

## Profile v2: group annotations

Version 2 ([ADR 0040](../adr/0040-writing-direction-annotation.md), point 3)
lets one file hold several samples, such as greetings in several scripts,
each in its own `traceGroup`. The JSON object, the document annotations and
the ink rules are those of v1. Only the meaning of four nested annotation
types changes.

1. An `annotation` directly inside a `traceGroup`, of type `truth`,
   `language`, `direction` or `source`, describes that group only. It replaces the
   document value, or the value of an enclosing group, for the traces of the
   group, nested groups included. A group without one of the four inherits
   the value. Groups nest freely, and the innermost value wins.
2. Each of the four types occurs at most once per group, with the same
   content rules as at document level: exact text, well-formed BCP 47, one of
   the four direction tokens. A repeated type, even with the same value, an
   unknown token, a malformed tag or element content make the profile
   invalid. So does a group with one of the four but no physical trace: the
   value would describe no ink.
3. Groups do not change stroke ordinals, which count physical traces in
   document order across group boundaries as in v1. `traceIds` still lists
   every trace, and group IDs still never identify a stroke.
4. `truth` and its spans stay in logical order, whatever the direction.
   `truthSpans` index the document `truth` only. A group `truth` has no spans
   in v2. The document `truth` may be absent when only groups are labelled.
5. Other annotation types inside a group, including `hand` and `seed`, stay
   outside the profile, as in v1.

Here the first word has no group value. The Persian word is right to left and
the Japanese word vertical, and inside it the group `ko` has its own truth.
Strokes 4 and 5 are both in `welcome`. Stroke 4 reads `こ`, stroke 5
`ようこそ`, both `ja-Hira` and `vertical-rl`.

```xml
<ink xmlns="http://www.w3.org/2003/InkML">
  <annotation type="truth">hi سلام ようこそ</annotation>
  <annotation type="source">synthetic example</annotation>
  <annotation type="language">und</annotation>
  <annotation type="direction">ltr</annotation>
  <annotation type="inkcommons-profile" encoding="application/json">
    {
      "version": 2,
      "traceIds": [],
      "truthSpans": [
        {"kind":"word","chars":{"start":0,"end":2},
         "ink":[{"stroke":0,"start":0,"end":2},{"stroke":1,"start":0,"end":2}]},
        {"kind":"word","chars":{"start":3,"end":7},
         "ink":[{"stroke":2,"start":0,"end":2},{"stroke":3,"start":0,"end":2}]}
      ],
      "recognition": null
    }
  </annotation>
  <traceGroup xml:id="hi">
    <trace>0 0, 0 2</trace>
    <trace>1 1, 1 2</trace>
  </traceGroup>
  <traceGroup xml:id="salam">
    <annotation type="truth">سلام</annotation>
    <annotation type="language">fa</annotation>
    <annotation type="direction">rtl</annotation>
    <trace>9 2, 6 2</trace>
    <trace>5 2, 4 1</trace>
  </traceGroup>
  <traceGroup xml:id="welcome">
    <annotation type="truth">ようこそ</annotation>
    <annotation type="language">ja-Hira</annotation>
    <annotation type="direction">vertical-rl</annotation>
    <annotation type="source">synthetic example, second hand</annotation>
    <traceGroup xml:id="ko">
      <annotation type="truth">こ</annotation>
      <trace>12 4, 13 4</trace>
    </traceGroup>
    <trace>12 6, 13 7</trace>
  </traceGroup>
</ink>
```

The same file is a [valid fixture](../../schema/examples/inkml-profile.v2/valid/);
each [invalid fixture](../../schema/examples/inkml-profile.v2/invalid/) breaks
one rule.

**Compatibility.** A v1 file reads exactly as before: its nested annotations
stay outside the profile. A reader that supports only v1 applies the general
rule to a v2 file: it rejects the unsupported version and keeps the original
XML, so it neither applies nor overwrites the profile. Readers that ignore the
profile read the same ink and document annotations. A writer keeps the
version it read and creates v1 by default. Upgrading to v2 is explicit and
adopts the nested annotations of the four types, which must then be valid.
Going back to v1 while groups carry values would silently change their
meaning, so it is refused.

## Capture context and start time

The site's capture pages (words, maths and multi-line captures) write one
top-level `<context>` with X, Y, T and F channels. Since 2026-12-19 it may
end with a standard InkML
[`<timestamp>`](https://www.w3.org/TR/InkML/#timestamp) element: the
absolute time of the first pen-down, from which the T channel ("ms from
first point of sample") counts. It is the last child of `<context>`, right
after `</traceFormat>`, with the `xml:id` `start` (unique beside the trace
IDs `t0`, `t1`…):

```xml
  <context>
    <traceFormat>
      <channel name="X" type="decimal"/>
      <channel name="Y" type="decimal"/>
      <channel name="T" type="decimal" units="ms"/>
      <channel name="F" type="decimal"/>
    </traceFormat>
    <timestamp xml:id="start" timeString="2026-12-19T17:17:15.851Z"/>
  </context>
```

- `timeString` is ISO 8601 UTC with milliseconds and `Z`, exactly
  `^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$`, and a real date that reads
  back unchanged (as `Date.prototype.toISOString` writes it).
- It is optional and goes with the sample's `startedAt` in the capture
  manifest: present with the same value when the manifest has `startedAt`,
  absent when it has none. Older captures have neither.
- The end of writing (`endedAt` in the manifest) is not in the InkML. It
  equals `startedAt` plus the last T to within 1 ms (the times are
  truncated to whole milliseconds); readers do not enforce this.
- Files keep UTC; pages that show the time show it in local time. Nothing
  is normalised.

The element is plain InkML, outside the annotation profile, whose version
stays 1. The generic reader skips it for the ink and exposes its
`timeString` as `Document::timestamp`. The capture readers check it against
the manifest with `inkcommons_eval::capture_times::inkml`; the site's
writer and reader do the same (`crates/wasm/js/collection.mjs`).

## Updates and failures

The host binds a request to an exact input revision. Apply a matching partial
or final snapshot by replacing the entire `recognition` value. Ignore stale
updates. A final ends its request. To discard a result, set it to `null`.

On addition, deletion, reordering, splitting, merging, point changes or changes
to channel interpretation, invalidate the old result and truth alignment.
Before saving edited ink, clear them, rebuild the ID table and request a new
reading. Retain truth and provenance only if still accurate. Restore alignments
only from a verified mapping to the new samples. Editing or normalising truth
also invalidates its spans. A metadata-only edit with unchanged input can keep
the result. Bounds and IDs cannot detect all edits, particularly changes that
preserve point counts. Revision tracking stays with the editor.
In v2, group values belong to their traces: an editor that cannot carry them
across an edit, including regrouping or moving traces between groups, refuses
to edit the file rather than drop or misplace them.

On malformed, ambiguous or unsupported data, reject the profile and preserve
the original XML, including unknown annotations. Do not repair or guess links.
A profile change needs a new ADR, version, schema, examples and bindings.

## Implementations

Enable `inkcommons-inkml/profile`. Use [profile::read and profile::update](../../crates/inkml/src/profile.rs)
on the original XML. The latter creates or updates the profile and checks
source bounds. The caller handles revision invalidation. Generic `read` exposes
the ink independently. Generic `write` generates new samples with rounded
values and zero defaults for missing time and force, so never use it to save
an imported document. `Profile::direction` holds the `direction` annotation as
`profile::Direction`; `inkrec batch` writes extra tables by direction when
samples carry it ([evaluation](../evaluation.md#scoring-files)).
`Profile::version` is 1 or 2, and `Profile::groups` lists the v2 groups with
their stroke ranges. `truth_of`, `language_of`, `direction_of` and
`source_of` give the effective value of one stroke, and `sample_direction`
the direction shared by all strokes, which `inkrec batch` uses.

The Rust reader supports explicit numeric samples with X/Y, optional T/F and
extra numeric channels, nested groups, inline formats and earlier local
format/context definitions used by the editor. It rejects difference and
wildcard encodings and intermittent channels. Full InkML validation is outside
its scope. See the [Julia types](../../ml/src/inkml.jl) (`INKML_DIRECTIONS`,
`InkMLGroup` and `inkml_group_value`; `read_inkml` returns `direction`,
`nothing` when absent, `version` and `groups`), the C reader
(`InkSample.groups` in `crates/preprocess-ffi/preprocess.h`) and the
[synthetic fixtures](../../eval/fixtures/) for training data without predictions.
