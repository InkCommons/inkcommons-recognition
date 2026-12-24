# 0017 · In-memory writer sessions

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17
- Task: [M5.1c · #86](https://github.com/InkCommons/inkcommons-recognition/issues/86)

## Context

The [M5.1a study](../research/m5.1-on-device-adaptation.md) found that
head updates can help some writers and hurt others. A writer needs to
compare both readers and reverse a correction without losing the ink.

## Decision

Expose an opt-in adapter beside the immutable base. Share the frozen
BiLSTM, keep a private head and Adam state and commit only validated
updates. Each call processes one confirmed sample. Retain one prior
state for undo. Reset discards pending features, both states and the
personal revision. Keep incremental lines on the base to avoid mixing
revisions within a cached line.

Use the [existing Wasm buffer and session pattern](0012-wasm-sessions.md)
with separate writer handles. Reset and import replace the handle.
The host runs the package in a worker and tracks its own request
generation when cancelling queued messages.

## Consequences

Both readers use the same batch decoding options, language resources
and v1 result schema. A changed head gets a distinct model revision.
Treat that revision as linkable and private. The host retains all ink
and obtains consent separately for training and export. The
[experimental bytes](../../crates/wasm/README.md#writer-adaptation)
support manual transfer only. M5.1d will decide persistent identity,
interchange, storage and revocation in a separate ADR.
