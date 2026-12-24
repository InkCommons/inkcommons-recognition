# 0038 · Session captures: several runs, one consent, one ZIP

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-19
- Task: Evaluate session basket (maintainer's request: chain several
  evaluations and export one file)

## Context

The Evaluate page will let a writer chain runs of different kinds in one
sitting: symbols, numbers, sentences, words, maths, texts on several lines.
The writer may also delete samples or whole runs before exporting, and
export once. Each run already has a single-run capture format with its own
readers and routing rules:

- words: the collection format, no `kind`;
- maths: `kind: "math"`, docs/data/math-capture.md, with test lists read once;
- multi-line: `kind: "multiline"`, ADR 0037, evaluation only;
- held-out lines: `kind: "line"`.

Those rules must keep applying per run. Single-run ZIPs must keep working
unchanged.

## Decision

- **A session kind**, `"kind": "session"`, version 1, in the same
  store-only ZIP dialect:
  - The top-level `manifest.json` holds what the writer answers once:
    `device`, `input`, `units`, `contributor`, `licence`, `publishable`.
  - It also holds a `session` id (16 lowercase hex digits, chosen by the
    page), `removed` (`runs` and `samples` deleted before export), and
    `runs`: up to 64 entries `{ dir, kind, removed? }`.
- **Each run is a single-run capture in `run-NN/`**: its own
  `manifest.json`, `refs.tsv` and InkML files, exactly as a single-run ZIP
  of its kind, minus the six shared keys.
  - A run that states one of the shared keys is refused: one consent per
    session.
  - `kind` in `runs[]` must match the run manifest (`words` when the run
    manifest has no `kind`). Sessions do not nest.
- **Readers expand, then reuse.** `inkcommons_eval::session_capture::expand`
  checks the session and returns each run as a single-run capture: its
  manifest completed with the shared keys. Every reader then checks and
  routes the run with its single-run rules:
  - `inkcorpus convert` takes the runs of its format from session ZIPs and
    extracted session directories and skips the others.
  - inkinbox (next change) files each run as its own capture folder,
    linked by the `session` id. Maths test lists stay read-once, and
    multi-line runs stay evaluation only, per run.
- **Deleted ink is absent.** A sample or run the writer removed is not in
  the ZIP at all. The manifest keeps only counts: `removed.runs`,
  `removed.samples` (those of the removed runs included), and a kept run's
  `removed`.
- **Compatibility.** Single-run ZIPs are unchanged. Readers older than this
  decision refuse a session ZIP as an unknown capture kind; nothing is
  misread.

## Consequences

- One consent block covers every run. A writer who wants different uses
  for different runs exports separate ZIPs, as today.
- A session's runs become separate corpus sessions. Runs with identical
  manifests in different sessions are told apart by their samples, as for
  single-run captures.
- The format is described in docs/data/session-capture.md, with the
  synthetic fixture `crates/corpora/tests/data/session-capture/`.
