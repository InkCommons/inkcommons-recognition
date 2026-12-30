# 0040 · Writing direction and per-group language annotations

- Status: accepted (2026-12-25, maintainer decision)
- Date: 2026-12-19
- Implementation: [#378](https://github.com/InkCommons/inkcommons-recognition/issues/378). Points 1, 2 and 4 are in [profile v1](../spec/inkml-profile.md); point 3 is [profile v2](../spec/inkml-profile.md#profile-v2-group-annotations), with `schema/inkml-profile.v2.json`. Readers and the editor in `inkcommons-core` still read v1 only.

## Context

[Profile v1](../spec/inkml-profile.md) describes one sample with one
document-level `language`. It does not record the writing direction. The
example vault now replays ten greetings from one InkML file. They are written
left to right, right to left (Arabic, Persian) and in vertical columns
(Traditional Chinese, Japanese). The direction is needed to read the ink in
order, to align truth spans and to train or evaluate direction-aware models.
It cannot always be inferred. Han characters and kana can be written
horizontally or vertically, and Mongolian columns run left to right.

The demo file (inkcommons-example-vault,
`video/obsidian-studio/greetings-data/Greetings.annotated.inkml`) groups each
greeting in a `traceGroup` with nested `truth`, `language`, `direction` and
`source` annotations. Profile v1 allows nested annotations but leaves them
outside the profile. The editor saves canonical InkML only. Core f9da9e5,
which the plugin pins, shows such a file as preview only. Later core versions
keep top-level annotations and refuse to move local ones onto regenerated
strokes.

## Proposal

1. Add a `direction` annotation type. Its value is one of the four tokens
   used by InkCommons Cursive's `Flow`:
   - `ltr`: horizontal lines, left to right, lines top to bottom;
   - `rtl`: horizontal lines, right to left, lines top to bottom;
   - `vertical-rl`: upright cells top to bottom, columns right to left;
   - `vertical-lr`: cells top to bottom, columns left to right
     (traditional Mongolian).
   The first two names follow the HTML `dir` attribute. The vertical names
   follow CSS `writing-mode`. Mixed-direction text keeps its base direction
   (`rtl` for Persian with embedded digits). The truth and its spans stay in
   logical order.
2. At document level, `direction` occurs at most once, next to `language`.
   Absence means unspecified, never `ltr`.
3. Inside a `traceGroup`, `truth`, `language`, `direction` and `source`
   describe that group only. A group annotation replaces the document value
   for its traces. Groups do not change stroke ordinals.
4. Recommend a script subtag in `language` when the script is not implied, or
   when the sample shows one of several scripts (`zh-Hant-TW`, `ja-Hira`,
   `ko-Hang`).

Point 1 and point 2 can join profile v1 as an optional annotation. The JSON
object does not change. Point 3 adds nested semantics and needs a profile
version 2, schema, fixtures and bindings, as the spec requires for a change.
The editor would also have to carry group annotations across edits, or
refuse to edit them as it does now.

## Consequences

- Readers that ignore the new annotation types read the same ink.
- Capture pages can record the direction they asked for. Evaluation can then
  report error rates by direction.
- Until a decision is taken, the demo vault keeps its replayed file canonical
  and the annotated copy beside it.
