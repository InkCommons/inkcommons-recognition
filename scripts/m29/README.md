# M2.9 run on GEEKR9

The plan is in [`ml/recipes/m2.9.toml`](../../ml/recipes/m2.9.toml) and the
decision rule in [`ml/scripts/m29_select.jl`](../../ml/scripts/m29_select.jl).
Same limits as M2.8 (option 2: at most 10 threads, nice 19, auto-pause
below 6 GiB, start only with MemAvailable of at least 12 GiB), plus the
host owner's condition on memory pressure: pause while PSI "full avg10" is
at or above 1%. It runs only on the maintainer's explicit go, in a slot the
host owner grants. No private ink goes to GEEKR9: the inputs are synthetic
corpora, PluColl NLUK v1 (approved), the M2.4c LM and the M2.8 (b)
checkpoints.

| Step | Where | Command |
| --- | --- | --- |
| 1. Regenerate the M2.8 and M2.9 corpora (byte-identical, from committed configs) | local | see the report, "Reproduction" |
| 2. Stage the work directory and its hashes | local | `scripts/m29/stage.sh STAGE MAIN_CHECKOUT M28_MODELS` |
| 3. Copy it | local | `rsync -a STAGE/ geekr9.home:inkcommons-m29/` |
| 4. Start the watcher, then the run | GEEKR9 | see below |
| 5. Follow | GEEKR9 | `cat ~/inkcommons-m29/progress.log ~/inkcommons-m29/watch.log` |
| 6. Copy back and verify | local | `scripts/m29/fetch.sh geekr9.home models/m29` |
| 7. Delete the remote work directory | local | `scripts/m29/cleanup.sh geekr9.home models/m29` |

Step 4, from `~/inkcommons-m29`:

```bash
setsid ./watch.sh > /dev/null 2>&1 < /dev/null &
cd repo
nix --extra-experimental-features "nix-command flakes" shell nixpkgs#julia-bin nixpkgs#cargo nixpkgs#rustc nixpkgs#gcc nixpkgs#git \
  -c setsid scripts/m29/run.sh > ../run.log 2>&1 < /dev/null &
```

- `run.sh` first writes `~/inkcommons-m29/pids`, then refuses to start below
  12 GiB of `MemAvailable` or without a readable `/proc/pressure/memory`,
  then checks `inputs.sha256` and refuses ink outside `data/generated` and
  the committed fixtures.
- Everything runs under `nice -n 19`: nine single-threaded training
  processes (seeds 7, 17, 27 × arms control, delayed, start), started a
  minute apart, each waiting for 9 GB of available memory; then at most 8
  single-threaded `inkrec` workers (at most 10 threads).
- `~/inkcommons-m29/pids` lists the process group (`pgid`), the run script,
  each training process and the watcher. To stop everything:
  `kill -TERM -- -$(awk '$1 == "pgid" {print $2}' ~/inkcommons-m29/pids)`.
- `watch.sh` logs `MemAvailable` and PSI "full avg10" every 10 s to
  `memory.log`. It stops the process group (SIGSTOP) when `MemAvailable`
  falls below 6 GiB or PSI full avg10 reaches 1%, and resumes it (SIGCONT)
  only when PSI is below 1% and `MemAvailable` is above 6 GiB (above 8 GiB
  after a memory pause). Every pause and resume, with its reason, goes to
  `watch.log`. It exits when `done` exists and never leaves the group
  stopped.
- `run.sh` scores validation, freezes the choice with the committed rule,
  then scores test, and finally writes `models/m29/outputs.sha256`.
- Expected time, from M2.8 on the same host and 1.5 times the processes:
  about 25 minutes of training and 25 minutes of scoring, plus any pauses.
