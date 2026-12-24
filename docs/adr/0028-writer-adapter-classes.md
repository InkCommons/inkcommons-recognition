# 0028 · Writer adapters for wider alphabets

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-18
- Task: M2.7r (release of the M2.7b checkpoint)

## Context

[ADR 0018](0018-writer-adapter-v1.md) limits writer adapters to models with
at most 126 classes, the size of the M2.5 preview (125 scalars and blank),
and so caps a `.icwa` snapshot at 65,132 bytes. The M2.7b checkpoint has
133 classes ([ADR 0026](0026-output-types.md) adds `* < = > ^ × °`).
`WriterAdapter::new` rejects it with "model exceeds writer limits", so the
website's adaptation page cannot start once the demo uses M2.7b. M2.7d
will add more scalars.

## Decision

- Allow writer adapters for models with up to **256 classes**, including
  blank. The other limits stay: at most 3 layers and 64 hidden units per
  direction, so W is at most 128.
- A snapshot is then at most `116 + 4 × 129 × 256 = 132,212` bytes. The
  WebAssembly wrapper's `MAX_ADAPTER_BYTES` follows.
- The `.icwa` layout and format version 1 do not change. Every valid
  snapshot stays valid. A snapshot remains bound to the SHA-256 of its base
  weights and alphabet, so an M2.5 adapter is refused by an M2.7b base as
  before. Hosts should explain that the adapter belongs to an earlier
  model rather than report a damaged file.

## Consequences

- The adaptation page works with M2.7b and with alphabets up to 255
  scalars without another format change.
- A head update costs about 6% more with 133 classes than with 126; the
  per-sample and per-run limits are unchanged.
- Writers must adapt again after a base upgrade, from their kept examples
  ([ADR 0019](0019-writer-sample-collections.md)) or by writing new ones.
