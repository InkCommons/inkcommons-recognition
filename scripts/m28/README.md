# M2.8 run on GEEKR9

The plan is in [`ml/recipes/m2.8.toml`](../../ml/recipes/m2.8.toml) and the
decision rule in [`ml/scripts/m28_select.jl`](../../ml/scripts/m28_select.jl).
Approved by the host owner under option 2 (at most 10 threads, nice 19,
auto-pause below 6 GiB, start only with MemAvailable of at least 12 GiB).
It runs after M7.7c, and only on the maintainer's explicit go. No private
ink goes to GEEKR9: the inputs are synthetic corpora, PluColl NLUK v1
(approved), the M2.4c LM and the M2.7b checkpoints.

| Step | Where | Command |
| --- | --- | --- |
| 1. Regenerate the M2.8 corpora (byte-identical, from committed configs) | local | see the report, "Reproduction" |
| 2. Stage the work directory and its hashes | local | `scripts/m28/stage.sh STAGE MAIN_CHECKOUT` |
| 3. Copy it | local | `rsync -a STAGE/ HOST:inkcommons-m28/` |
| 4. Start the watcher, then the run | GEEKR9 | see below |
| 5. Follow | GEEKR9 | `cat ~/inkcommons-m28/progress.log` |
| 6. Copy back and verify | local | `scripts/m28/fetch.sh HOST models/m28` |
| 7. Delete the remote work directory | local | `scripts/m28/cleanup.sh HOST models/m28` |

Step 4, from `~/inkcommons-m28`:

```bash
setsid ./watch.sh > /dev/null 2>&1 < /dev/null &
cd repo
nix --extra-experimental-features "nix-command flakes" shell nixpkgs#julia-bin nixpkgs#cargo nixpkgs#rustc nixpkgs#gcc nixpkgs#git \
  -c setsid scripts/m28/run.sh > ../run.log 2>&1 < /dev/null &
```

- `run.sh` first writes `~/inkcommons-m28/pids`, then refuses to start below
  12 GiB of `MemAvailable`, then checks `inputs.sha256` and refuses ink
  outside `data/generated` and the committed fixtures.
- Everything runs under `nice -n 19`: six single-threaded training
  processes, then at most 8 single-threaded `inkrec` workers (at most 10
  threads). Each training process waits for 9 GB of available memory.
- `~/inkcommons-m28/pids` lists the process group (`pgid`), the run script,
  each training process and the watcher. To stop everything:
  `kill -TERM -- -$(awk '$1 == "pgid" {print $2}' ~/inkcommons-m28/pids)`.
- `watch.sh` logs `MemAvailable` every 10 s, stops the process group below
  6 GiB and resumes it above 8 GiB. It exits when `done` exists.
- `run.sh` scores validation, freezes the choice with the committed rule,
  then scores test, and finally writes `models/m28/outputs.sha256`.
- Expected time, from M2.7b on the same host: about 15 minutes of training
  and 15 minutes of scoring.
