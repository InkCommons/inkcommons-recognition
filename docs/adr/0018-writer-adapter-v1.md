# 0018 · Writer adapter format v1 and local persistence

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17
- Task: [M5.1d · #88](https://github.com/InkCommons/inkcommons-recognition/issues/88)

## Context

[Writer sessions](0017-writer-sessions.md) let a writer compare a
personalised reader with an immutable base. The [pilot](../research/m5.1-on-device-adaptation.md)
needs a way to restore a chosen head across sessions and revoke it later.
An adapter derives from personal handwriting. Keep it on the device unless
the writer explicitly exports it. Training, saving and export each require
separate consent. In-memory use remains the default.

## Decision

Use the same binary snapshot in IndexedDB and in a local `.icwa` file
(media type `application/vnd.inkcommons.writer-adapter`). Use raw SHA-256
digests, little-endian u32 integers and IEEE 754 little-endian float32
parameters. Offsets are in bytes.

| Offset | Field |
| ---: | --- |
| 0 | Four ASCII bytes `ICWA` |
| 4 | Format version 1 |
| 8 | SHA-256 of the entire base safetensors file |
| 40 | SHA-256 of the exact ordered alphabet file |
| 72 | Line feature version |
| 76 | Input width W, twice the hidden size |
| 80 | Class count C, including blank |
| 84 | W × C weights in input-major order, classes contiguous, followed by C biases in class order |
| End − 32 | SHA-256 of every preceding byte |

Bind to the exact [model pair](0009-bilstm-ctc-format.md). The base
digest also covers the model revision, shapes and full feature settings.
Take dimensions from the validated base only. Allow 1–3 layers, even W
from 2 to 128 and C from 2 to 256 (126 before
[ADR 0028](0028-writer-adapter-classes.md)). Require exactly
`116 + 4 × (W + 1) × C` bytes, at most 132,212. Reject any header mismatch,
including the provisional `ICHEAD01` layout and unknown versions. New
layouts require a new version. Check the digest and require each value
to be finite and within 4 of its base parameter, as during training.
Only accept trusted files. The checksum detects damage but cannot
authenticate a writer or protect confidentiality.

Store full values to preserve float32 predictions exactly. A changed head
appends `+writer.` and the lowercase checksum hex to the base revision.
Omit ink, text, profile IDs, seed, samples, undo and optimiser state.
Validate in Rust before replacing the reader. Failure leaves the session
intact. Success resets Adam, step, undo and queue, retaining the local
seed. Further training starts a fresh run.

### Local lifecycle

- Key by opaque local profile and base hash. After a base upgrade start
  from the new base. Keep old snapshots available for deletion or use with
  their original model. Never migrate, apply or overwrite them implicitly.
- Keep the current snapshot and one previous snapshot in a single record.
  Each successful save gets a fresh auto-incremented database key as its
  storage version, independent of the file version and model revision.
  Compare the expected version (null for creation) and replace or delete
  inside one read-write transaction. The last committed writer wins.
  Stale tabs must reload and confirm before replacing. Deletion invalidates
  old versions even after recreation in the same database.
- Report success only on commit. Surface quota and other failures. Offer
  in-memory use or an explicit private export. Browser eviction can remove
  all records. Treat missing data as a reason to use the base.
- On revocation stop queued work and dispose sessions in all tabs and
  workers. The host coordinates live readers and checks consent on resume.
  Delete both snapshots for each saved base of that profile, retrying
  conflicts with fresh versions. Return to the base. Leave source ink
  intact. Separately saved captures and exported files remain under the
  writer's control.

## Consequences

Same-origin scripts and anyone using the browser profile may access these
bytes. Isolate the origin and keep profiles, files and linkable revisions
out of logs, telemetry and sync. Deletion cannot recall downloads or erase
copies held in memory by other applications. The optional JS module
owns storage. Rust takes bytes only. The recognition and InkML contracts
stay unchanged.
