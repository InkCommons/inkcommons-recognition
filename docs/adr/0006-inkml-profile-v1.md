# 0006 · InkML annotation profile v1

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17

## Context

[ADR 0003](0003-recognition-result-v1.md) leaves the association between
stroke indices and saved ink to the host. The editor exports full and compact
traces without IDs. Several readings may share ink, and a single character
can span part of a cursive trace and a later accent. Rewriting traces to add
IDs or wrapping them in new groups risks changing the original drawing.

## Decision

Adopt the [v1 profile](../spec/inkml-profile.md) for M0.5. Keep truth and
provenance in simple top-level InkML annotations. One JSON text annotation
holds the profile version, optional ID mapping, ground-truth alignment and
one replaceable result conforming to M0.4. The result schema stays unchanged.

Count physical traces in document order through nested groups. Check existing
`xml:id` values when a mapping is supplied. This works for ID-less samples and
avoids storing a second alignment in one-based, inclusive W3C views. The
editor tracks input revisions and invalidates stale results and alignments.

## Consequences

- Ordinary InkML consumers can display the ink and read the reference text.
  Editors must retain the XML to preserve annotations they do not interpret.
- Rust uses a read-only XML tree with source ranges to replace annotations
  without serialising the drawing. This costs memory proportional to document
  size. JSON support remains optional for WebAssembly callers.
- ID and bounds checks catch broken references. They cannot establish that
  unchanged indices still describe the same samples after an edit.
- The profile covers one whole-document reading. Multiple simultaneous
  requests or independent region results would require a new decision.
