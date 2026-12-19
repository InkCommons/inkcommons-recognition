# M8.11 remote training

The rules are in [`eval/thresholds/m8.11-real-gap.toml`](../../eval/thresholds/m8.11-real-gap.toml).
Training was stopped on the local host on 2026-12-19 (no training there),
after 9 of the 18 arm models had finished. The remaining jobs
([`jobs.tsv`](jobs.tsv): 2 pair models, 7 context models and the 3 isolated
symbol classifiers of the side measurement) run on a shared host, only with
the maintainer's and the host coordinator's go. Validation, the real dev set
and the real test set are scored locally: no real ink is staged.

Terms: `nice -n 19`, at most 10 threads (two jobs, each 1 Julia thread,
3 BLAS threads and 1 GC thread), start only with MemAvailable of at least
12 GiB, pause on MemAvailable < 6 GiB, PSI memory `full avg10` >= 1 %, any
Nix build (processes of users `nixbld*`) or a load above 16. At most about
3 GB in `~/inkcommons-m811`, deleted at the end.

| Step | Where | Command |
| --- | --- | --- |
| 1. Stage the work directory and its hashes | local | `scripts/m811/stage.sh STAGE` |
| 2. Copy it | local | `rsync -a STAGE/ HOST:inkcommons-m811/` |
| 3. Start the watcher, then the run | host | see below |
| 4. Follow and fetch finished models, as often as wanted | local | `scripts/m811/fetch.sh HOST` |
| 5. Delete the remote work directory | local | `scripts/m811/cleanup.sh HOST` |

Step 3, from `~/inkcommons-m811` (Julia on the PATH; otherwise wrap the
second command in `nix --extra-experimental-features "nix-command flakes"
shell nixpkgs#julia-bin -c ...`):

```bash
rm -f done; setsid ./watch.sh > /dev/null 2>&1 < /dev/null &
cd repo && setsid scripts/m811/run.sh > ../run.log 2>&1 < /dev/null &
```

- `run.sh` first writes `~/inkcommons-m811/pids` (process group, run
  script, then each trainer), refuses to start below 12 GiB of
  MemAvailable, checks `inputs.sha256` and refuses any ink file or private
  path. Each trainer waits for 9 GB of available memory.
- It is resumable: a job whose checkpoint exists is skipped, so after a
  power-off, start step 3 again. Each model is written to
  `repo/models/m8.11/<arm>/<seed>/<kind>/` as soon as it finishes.
- `fetch.sh` copies every finished model (its `run.json` exists) and checks
  its weights against the `model_sha256` of that `run.json`.
- To stop everything: `kill -TERM -- -$(awk '$1 == "pgid" {print $2}' ~/inkcommons-m811/pids)`.
