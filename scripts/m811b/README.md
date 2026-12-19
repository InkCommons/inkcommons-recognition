# M8.11b remote training

The rules are in [`eval/thresholds/m8.11b-targeted.toml`](../../eval/thresholds/m8.11b-targeted.toml).
Nothing is generated or trained on the local host. One staged run on a
shared host (WULFENIX), only with the maintainer's and the host
coordinator's go and after the M2.9 run there has finished, does both:

1. the targeted validation corpus (V5, `math-m811b-valid.toml`), pruned to
   its valid split;
2. one arm at a time (O, S, D, OSD): its synthetic corpus and pair
   features, then the six jobs of [`jobs.tsv`](jobs.tsv) for that arm (a
   pair model and a context model for seeds 7, 8 and 9), then its corpus
   and features are deleted.

The baseline arm is the M8.11 arm A and is not retrained. Validation, the
real dev set and the real test set are read locally: no real ink is
staged. The generators are the release binaries `inksynth` and `inkrec`,
built locally from the staged commit (`bin/`); nothing is installed on the
host.

Terms: `nice -n 19`, at most 10 threads (one generator, or two trainers
with 1 Julia thread, 3 BLAS threads and 1 GC thread each), start only with
MemAvailable of at least 12 GiB, pause on MemAvailable < 6 GiB, PSI memory
`full avg10` >= 1 %, any Nix build (processes of users `nixbld*`), a load
above 16 or a live process of the M2.9 run (`~/inkcommons-m29/pids`), and
log every pause. The work directory `~/inkcommons-m811b` stays under about
3 GB (one arm's ink and features at a time, about 1.1 GB, plus the Julia
depot), and is deleted at the end.

| Step | Where | Command |
| --- | --- | --- |
| 0. Check that M2.9 has finished: no live process in `~/inkcommons-m29/pids`, or no such directory | host | see `launch.sh` |
| 1. Stage the work directory, binaries and hashes | local | `scripts/m811b/stage.sh STAGE` |
| 2. Copy it, start the watcher, then the run | local | `scripts/m811b/launch.sh HOST STAGE` |
| 3. Follow and fetch finished models and V5, as often as wanted | local | `scripts/m811b/fetch.sh HOST` |
| 4. Delete the remote work directory | local | `scripts/m811b/cleanup.sh HOST` |
| 5. Baseline, inputs, validation, dev, selection | local | `scripts/m8.11b.sh baseline`, `inputs`, `validate`, `dev`, `select` |
| 6. Final test, list v3, once, only when the maintainer has captured it and says so | local | `scripts/m8.11b.sh test [ZIP]` |

`launch.sh` refuses to start while the M2.9 run has a live process, copies
the stage and runs, from `~/inkcommons-m811b` (Julia on the PATH):

```bash
rm -f done; setsid ./watch.sh > /dev/null 2>&1 < /dev/null &
cd repo && setsid scripts/m811b/run.sh > ../run.log 2>&1 < /dev/null &
```

- `run.sh` first writes `~/inkcommons-m811b/pids` (process group, run
  script, then each trainer), refuses to start below 12 GiB of
  MemAvailable, checks `inputs.sha256` and refuses any ink file or private
  path. Each trainer waits for 9 GB of available memory.
- It is resumable: finished models, corpora and features are skipped, so
  after a power-off or a stop, run `launch.sh` again (it keeps what is
  there). Each model is written to
  `repo/models/m8.11b/<arm>/<seed>/<kind>/` as soon as it finishes.
- `fetch.sh` copies every finished model (its `run.json` exists) and checks
  its weights against the `model_sha256` of that `run.json`.
- To stop everything: `kill -TERM -- -$(awk '$1 == "pgid" {print $2}' ~/inkcommons-m811b/pids)`.
