# 0027 · Mark order in model metadata

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-18
- Task: M2.7r (release of the M2.7b checkpoint)

## Context

[ADR 0024](0024-delayed-mark-reordering.md) says that a model retrained on
reordered ink must record its mark order with the weights, and that a later
ADR must add the metadata field before such a model is published. M2.6b and
M2.7b trained on ink read in the `strokes` order. Their training manifests
(`run.json`) record `mark_order = "strokes"`, but the
[model format](../spec/model-format.md) has no key for it, so the published
file cannot say how it expects to be read.

The maintainer approved publishing the M2.7b checkpoint
(`c7d8b57b…bc015`) as the public preview. Every number in the
[M2.7b report](../../eval/reports/m2.7b-retrain.md) refers to those exact
bytes.

## Decision

1. The safetensors `__metadata__` object gains one **optional** key,
   `mark_order`, with the value `off`, `strokes` or `split`: the
   [delayed-mark mode](../spec/delayed-marks.md) applied to every training
   sample before `preprocess`. The format version does not change: loaders
   already ignore additional metadata.
2. An absent key means the order is **not recorded**. Hosts then follow the
   model card. Models up to and including M2.7b carry no key: the M2.5
   preview was trained in writing order (`off`), M2.6b and M2.7b in
   `strokes`.
3. `InkCommonsML.save_model` writes the key when `metadata` has a
   `mark_order` field and rejects any other value. Training scripts that
   reorder ink should pass it from now on.
4. The runtime does not read the key yet. The recogniser default stays
   `strokes` (ADR 0024). Choosing the mode from the key, or warning when a
   request disagrees with it, is a later change to `crates/recognizer`.
5. The M2.7b checkpoint is published **byte for byte as evaluated**,
   without the key. Rewriting its header would change its hash and publish
   bytes that were never scored. Its model card states the training order
   (`strokes`) and that the header predates this ADR.

## Consequences

- New exports can declare their mark order; nothing breaks for existing
  files or loaders.
- For the M2.7b preview the model card, not the file, is the record of the
  mark order. The next published checkpoint should carry the key.
- No shared contract changes: the model format is not shared with
  `inkcommons-core`.
