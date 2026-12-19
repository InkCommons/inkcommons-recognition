# M8.12 remote training

The rules are in [`eval/thresholds/m8.12-targeted.toml`](../../eval/thresholds/m8.12-targeted.toml).
No training runs on the local host. The 24 jobs of [`jobs.tsv`](jobs.tsv)
(arms O, S, D and OSD, seeds 7, 8 and 9, a pair model and a context model
each) run on a shared host (planned: WULFENIX), only with the maintainer's
and the host coordinator's go. The baseline arm is the M8.11 arm A and is
not retrained. Validation, the real dev set and the real test set are scored
locally: no real ink is staged.

Terms: `nice -n 19`, at most 10 threads (two jobs, each 1 Julia thread,
3 BLAS threads and 1 GC thread), start only with MemAvailable of at least
12 GiB, pause on MemAvailable < 6 GiB, PSI memory `full avg10` >= 1 %, any
Nix build (processes of users `nixbld*`) or a load above 16, and log every
pause. At most 3 GB in `~/inkcommons-m812` (`stage.sh` refuses more; about
2.3 GB expected), deleted at the end. Nothing is installed system-wide.

| Step | Where | Command |
| --- | --- | --- |
| 0. Synthetic corpora and pair features (no training) | local | `scripts/m8.12.sh corpora` |
| 1. Stage the work directory and its hashes | local | `scripts/m812/stage.sh STAGE` |
| 2. Copy it | local | `rsync -a STAGE/ HOST:inkcommons-m812/` |
| 3. Start the watcher, then the run | host | see below |
| 4. Follow and fetch finished models, as often as wanted | local | `scripts/m812/fetch.sh HOST` |
| 5. Delete the remote work directory | local | `scripts/m812/cleanup.sh HOST` |
| 6. Baseline, validation, dev, selection | local | `scripts/m8.12.sh baseline`, `validate`, `dev`, `select` |
| 7. Final test, list v3, once | local | `scripts/m8.12.sh test [ZIP]` |

Step 3, from `~/inkcommons-m812` (Julia on the PATH; otherwise wrap the
second command in `nix --extra-experimental-features "nix-command flakes"
shell nixpkgs#julia-bin -c ...`):

```bash
rm -f done; setsid ./watch.sh > /dev/null 2>&1 < /dev/null &
cd repo && setsid scripts/m812/run.sh > ../run.log 2>&1 < /dev/null &
```

- `run.sh` first writes `~/inkcommons-m812/pids` (process group, run
  script, then each trainer), refuses to start below 12 GiB of
  MemAvailable, checks `inputs.sha256` and refuses any ink file or private
  path. Each trainer waits for 9 GB of available memory.
- It is resumable: a job whose checkpoint exists is skipped, so after a
  power-off or a stop, start step 3 again. Each model is written to
  `repo/models/m8.12/<arm>/<seed>/<kind>/` as soon as it finishes.
- `fetch.sh` copies every finished model (its `run.json` exists) and checks
  its weights against the `model_sha256` of that `run.json`.
- To stop everything: `kill -TERM -- -$(awk '$1 == "pgid" {print $2}' ~/inkcommons-m812/pids)`.
