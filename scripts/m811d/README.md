# M8.11d remote fine-tuning

The rules are in [`eval/thresholds/m8.11d-real.toml`](../../eval/thresholds/m8.11d-real.toml).

## Local, private preparation

The real training ink is one consented capture of the Evaluate page (both
uses ticked). It stays in a private directory outside the repository
(`PRIVATE` below) and is never committed. Everything from the capture to
the features runs on the local host:

| Step | Command |
| --- | --- |
| 1. Corpus from the capture | `inkcorpus convert --format math-capture --input DIR --dataset inkcommons-volunteer-math --out PRIVATE/corpus` (DIR: the unpacked zip) |
| 2. Align each stroke to a symbol of the reference LaTeX (M8.11 preview models) | `inkrec math-align models/m8.11/a/7/pairs models/m8.11/a/7/context PRIVATE/corpus eval-extra PRIVATE/aligned` |
| 3. 50 augmented versions of each aligned formula, seed 811 | `inkrec math-augment PRIVATE/aligned PRIVATE/augmented 50 811` |
| 4. Pair features | `inkrec math-pairs PRIVATE/augmented PRIVATE/features` |

Look at the alignments before going on: a formula whose strokes are
misassigned is dropped by hand.

## Remote run

Only features and models are staged: the arm A synthetic features, the
real features (step 4, with their `corpus` path replaced by a generic name)
and the M8.11 arm A models of seeds 7, 8 and 9. No ink, no capture, no
index. One staged run on a shared host (WULFENIX), only with the
maintainer's and the host coordinator's go, trains the 24 jobs of
[`jobs.tsv`](jobs.tsv): a pair and a context model for arms f00, r05, r15
and r30 and seeds 7, 8 and 9, each fine-tuned from the arm A model of its
seed. The baseline arm is the M8.11 arm A and is not retrained. Validation,
the real dev set and the real test set are read locally.

Terms: `nice -n 19`, at most 8 threads (two trainers with 1 Julia thread,
3 BLAS threads and 1 GC thread each), start only with MemAvailable of at
least 12 GiB, pause on MemAvailable < 6 GiB, PSI memory `full avg10` >= 1 %,
any Nix build, a load above 16 or a live process of the M2.9 run, and log
every pause. The work directory `~/inkcommons-m811d` stays under 3 GB
(about 0.6 GB staged plus the Julia depot), and is deleted at the end; the
deletion is verified.

| Step | Where | Command |
| --- | --- | --- |
| 1. Stage features, init models and hashes | local | `scripts/m811d/stage.sh STAGE SYNTHETIC PRIVATE/features models/m8.11/a` |
| 2. Copy it, start the watcher, then the run | local | `scripts/m811d/launch.sh HOST STAGE` |
| 3. Fetch finished models, as often as wanted | local | `scripts/m811d/fetch.sh HOST` |
| 4. Delete the remote work directory and verify | local | `scripts/m811d/cleanup.sh HOST [PATTERN...]` |
| 5. Baseline, inputs, validation, dev, selection, freeze | local | `scripts/m8.11d.sh baseline`, `inputs`, `validate`, `dev`, `select`, `freeze` |
| 6. Final test, list v3, once, only when the maintainer has captured it and says so: M8.11 A seed 7 without and with the prior, and the frozen pick with the prior; registry exclusions applied by `ml/scripts/m8_11d_exclude.jl`; scores as read and with decimal separators merged; `models/m8.11d/test.json` marks the list as spent | local | `scripts/m8.11d.sh test CAPTURE_DIR` |

- `run.sh` writes `~/inkcommons-m811d/pids`, refuses to start below 12 GiB
  of MemAvailable, checks `inputs.sha256` and refuses any ink or archive.
  Each trainer waits for 9 GB of available memory.
- It is resumable: a model with its `run.json` is skipped, so after a stop
  run `launch.sh` again.
- `fetch.sh` checks every model's weights against the `model_sha256` of
  its `run.json`.
- `cleanup.sh` lists the remote home directory and counts entries named
  `m811d` and files holding the real feature set's name or any PATTERN
  (for example the capture id, given on the command line only); both counts
  must be 0.
- To stop everything: `kill -TERM -- -$(awk '$1 == "pgid" {print $2}' ~/inkcommons-m811d/pids)`.
