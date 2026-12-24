# 0003 · Recognition result v1

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17

## Context

Editors need to display alternatives, highlight cursive ink and replace a
provisional reading as the pen moves. The draft used inclusive point ends and
exclusive text ends. The editor's InkML writer emits ordered traces without
individual IDs. Compact drawings can omit time and pressure.

## Decision

Adopt the [v1 result contract](../spec/recognition-result.md) for M0.4.
Each snapshot identifies the decoding language, producing model and revision.
A partial update replaces the whole previous snapshot, so a recogniser can
revise earlier letters and their alignments without a patch protocol.

Rank candidates by confidence in [0, 1]. Editors can display a bounded score
without knowing a decoder's log scale. Scores carry no guarantee of calibration
across snapshots or models.

Use zero-based, half-open ranges for both text and ink. Unicode scalar offsets
give Rust, Julia and JavaScript a common unit despite their different string
indexing rules. Word and character spans can each reference several point
ranges in the original strokes. This covers connected letters and delayed marks
while preserving every trace.

## Consequences

- The host tracks input revisions and maps stroke ordinals to source traces.
  M0.5 owns the persistent InkML association.
- Readers reject unknown versions and check semantic constraints in addition
  to the JSON Schema. Source bounds require access to the original ink.
- Version 0 was a draft. Its inclusive point ends cannot be interpreted as v1.
  Future changes require a new ADR and contract version.
