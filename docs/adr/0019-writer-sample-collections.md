# 0019 · Writer sample collections and reproducible head rebuilds

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17
- Task: [M5.1f · #92](https://github.com/InkCommons/inkcommons-recognition/issues/92)

## Context

An [adapter snapshot](0018-writer-adapter-v1.md) contains only a head.
It cannot recover examples, undo an arbitrary correction or identify
which writer supplied a label. Editing and combining sessions requires
access to the confirmed samples. The [pilot](../research/m5.1-on-device-adaptation.md)
also found individual regressions, so compare a candidate with the base
before deciding whether to keep it.

## Decision

Keep an ordered collection for one writer on one device. Obtain separate,
revocable opt-in consent to retain samples. Keep sessions in memory by
default. Training, saving a head, importing a collection and exporting
either kind of file are independent choices. No uploads, sync, analytics
or logging of ink, references, readings, hashes or personal revisions.
Treat local storage, downloads and derived data as identifying. Isolate
the origin and warn about shared profiles, same-origin scripts and eviction.

### Local record and editing

The host owns the collection and revision. Keep immutable source XML
including every trace, channel and annotation, or the original pad strokes
before first export. Each record also has an opaque local ID, sample
language, exact confirmed reference, original prompt, device category,
pointer type per stroke, optional base reading with its model and decoder
revision, session-relative creation time if known, and flags for exclusion
and unresolved conflicts. Leave missing readings and times unknown.
Never train on inferred truth, prompts or predictions.

- Hash the ordered geometry after Rust feature-v1 height normalisation
  (before resampling, zero slant and baseline). For each stroke feed its
  u32 point count and every float32 X,Y pair in little-endian order to
  SHA-256, canonicalising signed zeros. Include empty strokes. Time and
  force stay in the source but do not distinguish model inputs. The sample
  key is SHA-256 of that raw digest followed by the exact UTF-8 reference.
  This conservative check can flag separate repetitions of simple shapes.
- Merge only after confirming the same writer. Preserve existing order
  and append new records in import order. Archive ordinals are file-local.
  Flag matching keys for review, keep the existing selection and never
  silently discard either source. Block conflicting labels for one geometry
  until the writer selects or corrects a reference. Keep exclusions across
  merges. The rebuild rejects repeated active geometry even across splits.
- Relabelling changes the reference and key. Preserve the source and clear
  any derived truth alignment. Exclusion removes a sample from both training
  and evaluation. On edits cancel pending jobs, invalidate reports and
  discard stale replies by collection revision. Rebuild from the base.
  Never combine heads or apply a candidate automatically.

### Private interchange

Use the [capture page's v1 export](https://github.com/InkCommons/inkcommons.github.io/blob/d89eb2cdd0010a41d0714b9fb59ae582e327839c/recognition/capture/export.js).
One ZIP per list and device category. Store UTF-8 files without compression
or extra fields and use the fixed DOS date 1980-01-01. Number selected
records from one, padded to at least four digits.

- `word-0001.inkml`, etc. use [profile v1](../spec/inkml-profile.md) with
  X/Y in CSS pixels, T in ms from the first point, F as pointer pressure,
  source `inkcommons-capture`, confirmed truth, language, trace IDs
  `t0`, `t1`, etc., empty truth spans and null recognition.
- `refs.tsv` pairs each extensionless ID with the same exact text, one
  tab and LF per record, no header or control characters in labels.
- `manifest.json` records version 2, list (`fr`, `en` or `custom`),
  language (respectively `fr`, `en` or `und`), device, units, the
  writer's credit and uses in `contributor` and ordered samples with ID,
  file, prompt, corrected flag and pointer types.
  Keep local readings, flags, creation times, keys and split out of the ZIP.
  Amended 2026-12-19: each sample may record when it was written,
  `startedAt` and `endedAt` (UTC), with the matching InkML context
  timestamp ([contribution protocol](../data/contribution-protocol.md#input-method-and-readings)).
  Local record times still stay out.
  [ADR 0025](0025-contributor-credit-and-uses.md#capture-zip-manifest)
  defines `contributor`, and the optional `licence` and `publishable`
  keys that record the writer's CC BY 4.0 licence. A ZIP without a
  licence is not publishable. Version 1 has none of these and still
  reads, as a personal export with no uses.

Export only an explicit selection. Relabel a copy of the capture truth
and regenerate references and manifest together. Preserve trace text
exactly. Reject unsupported XML or inconsistent archives and retain the
original file. The helper is specific to the capture producer. It does
not convert arbitrary InkML. The shared contracts and ICWA v1 stay unchanged.

### Rebuild and comparison

Freeze the ordered active list, base, seed, epochs, rate and holdout count.
Use [writer session](0017-writer-sessions.md) validation, frozen encoder
and Adam with fresh moments. For each draw hash little-endian u32 seed
and counter with SHA-256. Read the first four bytes as little-endian u32,
reduce modulo remaining length and remove that item preserving order.
Draw holdout indices first with counters descending from 2³²−1. For each
epoch start again with the ordered training subset and draw using the
number of updates so far. A single pass without holdout matches a seeded
incremental queue at the same rate within its limits.

Compare both heads on the same held-out samples using greedy CTC without
language resources. Report literal exact matches and [strict CER](../evaluation.md),
summing per-sample edits and reference lengths before division. Count
a missing reading as empty. Repeated spellings can cross this sample
split. The comparison applies to the current writer and collection.
Performance on unseen words or writers remains unknown. Changing the
selection or order can change the split. Keep the report with the input
revision and parameters. Only return the evaluated head on request.
An explicit zero holdout trains on all samples and returns no scores.

### Deletion and revocation

On deletion remove the selected collection copies, labels, readings,
hashes, caches and backups. Invalidate affected heads including previous
snapshots, switch to the base and offer a fresh rebuild with consent.
On revocation stop work and dispose sessions in all tabs and workers.
Recheck consent on resume. Erase the revoked collection and dependent
state across all model versions, following ADR 0018 for saved heads.
Surface failures and retry conflicts. Preserve independent source
documents. Explain that exported files and copies in other applications
remain under the writer's control.

## Consequences

The [bounded API](../../crates/wasm/README.md#rebuilding-from-a-collection)
needs no persistent store. The editor owns consent, selection, conflict
resolution, storage and revocation. Importing an adapter alone cannot
restore the collection. CPU work can span seconds, so use a worker and
provide cancellation. See the [synthetic timings](../../eval/reports/m5.1f-rebuild.md).
