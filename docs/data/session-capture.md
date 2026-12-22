# Session capture format

A session ZIP chains several runs of the Evaluate page (and later the
capture page), possibly of different kinds, under one consent block. The
decision is ADR 0038. The single-run formats it reuses are:

- words: the collection format, no `kind` (contribution-protocol.md);
- maths: `kind: "math"` (math-capture.md);
- multi-line: `kind: "multiline"` (multiline-capture.md);
- held-out lines: `kind: "line"` (line-heldout-capture.md).

## Layout

```text
manifest.json            the session manifest
run-01/manifest.json     a single-run manifest without the shared keys
run-01/refs.tsv
run-01/word-0001.inkml   …the run's files, named as in its own format
run-02/…
```

The ZIP uses the same store-only dialect as single-run ZIPs: no compression,
no directory entries, fixed dates. Names are `manifest.json` or
`run-NN/<name>`, one level deep, for listed runs only.

## Session manifest

```json
{
  "version": 1,
  "kind": "session",
  "session": "5e55104cafe00001",
  "device": "tablet",
  "input": { "method": "stylus-screen", "guessed": "stylus-screen" },
  "units": { "X": "CSS px", "Y": "CSS px", "T": "ms from first point of sample", "F": "PointerEvent.pressure" },
  "contributor": { "version": 1, "credit": "anonymous", "uses": { "evaluation": true, "training": false } },
  "licence": { "id": "CC-BY-4.0", "url": "https://creativecommons.org/licenses/by/4.0/legalcode.en", "accepted": true },
  "publishable": true,
  "removed": { "runs": 1, "samples": 3 },
  "runs": [
    { "dir": "run-01", "kind": "words", "removed": 1 },
    { "dir": "run-02", "kind": "math" },
    { "dir": "run-03", "kind": "multiline" }
  ]
}
```

- The six **shared keys** (`device`, `input`, `units`, `contributor`,
  `licence`, `publishable`) have the meaning and the checks of the
  single-run formats. They are stated once, here, and never in a run.
- The optional **writer profile** (`writer`,
  [writer-profile.md](writer-profile.md), ADR 0042) is shared the same
  way when present: stated once here, copied to every run, refused in a
  run manifest. Absent, the runs have none.
- `session`: 16 lowercase hex digits, chosen at random by the page. The
  intake links the runs' captures with it.
- `runs`: 1 to 64 entries in order. `dir` is `run-01`, `run-02`, … in that
  order. `kind` is `words`, `math`, `multiline` or `line`. `removed`
  (optional, default 0) counts the samples the writer deleted from that run.
- `removed`: `runs` counts the runs the writer deleted whole; `samples`
  counts every deleted sample, those of deleted runs included, so it is at
  least the sum of the runs' `removed`.

## Runs

Each `run-NN/` is a single-run capture of its kind, file for file, except
that its `manifest.json` leaves out the six shared keys. A run that states
one of them is refused. A run manifest's `kind` must match its `runs[]` entry
(no `kind` for `words`).

Readers call `inkcommons_eval::session_capture::expand`. It checks the rules
above and returns each run with its manifest completed with the shared keys.
Each run is then read and routed exactly as the single-run capture it
becomes:

- **Maths runs** on a test list are read once.
- **Multi-line runs** are for evaluation only; each sample's split comes
  from the prompt list.
- **Words runs** follow the words rules.

The writer's uses apply to every run.

## Deleted samples

A sample or run the writer deleted before export is not in the ZIP: no ink,
prompt or reading. Only the counts above remain.

## Conversion and intake

- `inkcorpus convert --format math-capture` and `--format multiline-capture`
  read session ZIPs and extracted session directories among their inputs.
  They convert the runs of their kind and skip the others. Each run counts
  as one capture session in the corpus manifest, and the same session given
  twice is refused.
- inkinbox checks every run first, then files each run as its own capture
  folder, with its single-run rules, linked by the session id
  (`SESSION.json`; docs/data/ingest.md). inkinbox builds older than this
  format refuse a session ZIP as an unknown capture kind.

## Fixture

`crates/corpora/tests/data/session-capture/` is a synthetic session (no
human handwriting). It holds a words run from the site's numbers fixture, a
maths run on list 2 and a multi-line run on p01, p08 and p09, with 3
removed samples, one of them in the words run.
