# M2.9 run on WULFENIX

The plan is in [`ml/recipes/m2.9.toml`](../../ml/recipes/m2.9.toml) and the
decision rule in [`ml/scripts/m29_select.jl`](../../ml/scripts/m29_select.jl).
The maintainer approved this host directly (WULFENIX: i7-13700K, 24
threads, 31 GiB, NixOS, Julia and the Rust toolchain on `PATH`). GEEKR9 is
not used. Nothing trains on the local machine.

Conditions:

- **Threads and priority:** at most 10 threads in total, every process at
  nice 19.
- **Start:** only with MemAvailable of at least 12 GiB and at least 5 GiB
  of free disk.
- **Pause** (SIGSTOP on the run's process group) while any of these holds,
  then resume (SIGCONT) once none does. Every pause and resume is logged
  with its reasons.
  - MemAvailable below 6 GiB.
  - PSI memory "full avg10" at or above 1%.
  - Any `nixbld*` process running: the host is a Nix remote builder.
  - The 1-minute load above 16.
- **Disk:** the root disk is nearly full. The stage holds about 1 GB, and
  no large intermediate file is left. See "Disk" below.
- **Shutdown:** the host may be switched off at any time. Every arm and
  seed is resumable, and each seed is copied back as soon as it is
  trained.
- **No private ink** goes to WULFENIX. The inputs are synthetic corpora,
  PluColl NLUK v1 (approved), the M2.4c LM and the M2.8 (b) checkpoints.
- **Hands off:** the Converix node agent and the Incus and VirtualBox VMs
  are never touched. The scripts signal only the run's own processes.

| Step | Where | Command |
| --- | --- | --- |
| 1. Regenerate the M2.8 and M2.9 corpora (byte-identical, from committed configs) | local | see the report, "Reproduction" |
| 2. Stage the work directory and its hashes | local | `scripts/m29/stage.sh STAGE MAIN_CHECKOUT M28_CHECKOUT` |
| 3. Check the disk, then copy | local | `ssh wulfenix.home df -h /`, then `rsync -a STAGE/ wulfenix.home:inkcommons-m29/` |
| 4. Start the watcher, then the run | WULFENIX | see below |
| 5. Follow, and copy each seed back when trained | local | `scripts/m29/follow.sh wulfenix.home models/m29` |
| 6. Copy back and verify | local | `scripts/m29/fetch.sh wulfenix.home models/m29` |
| 7. Stop anything left, delete the work directory, confirm no process | local | `scripts/m29/cleanup.sh wulfenix.home models/m29` |

Step 4, from `~/inkcommons-m29`. The same two commands also resume after
a shutdown:

```bash
nice -n 19 setsid ./watch.sh > watch.out 2>&1 < /dev/null &
cd repo
nice -n 19 setsid scripts/m29/run.sh >> ../run.log 2>&1 < /dev/null &
```

- **The watcher** writes a fresh `~/inkcommons-m29/pids`, so ids left from
  before a restart are never signalled.
  - `run.sh` adds its process group (`pgid`), itself and each training
    process.
  - To stop everything:
    `kill -TERM -- -$(awk '$1 == "pgid" {print $2}' ~/inkcommons-m29/pids)`.
- **Logs:** every 10 s, the watcher logs MemAvailable, PSI full avg10,
  the load and the number of `nixbld*` processes to `memory.log`.
  `watch.log` records every pause and resume with its reasons.
  - After a memory pause, it resumes only above 8 GiB.
  - After a load pause, it resumes only at a load of 12 or below. While
    paused, the run's own nine processes no longer count in the load, so
    this avoids flapping.
  - It exits when `done` exists and never leaves the group stopped.
- **Before starting,** `run.sh` checks the start conditions and
  `inputs.sha256`. It refuses ink outside `data/generated` and the
  committed fixtures.
- **Build:** `run.sh` builds `inkrec` and the preprocessing library
  (`cargo -j4`), then deletes the Rust intermediates and the Cargo
  registry.
- **Toolchains:** `julia` and `rustc` on `PATH` are juliaup and rustup
  shims. `env.sh` resolves the real binaries with the owner's settings
  before it moves `HOME` into the work directory.
- **Julia packages:** the run uses its own Julia depot, not the owner's.
  `stage.sh` copies `ml/Manifest.toml` from the tested local environment
  (the file is not committed), so the run gets the same package
  versions.
- **Training and scoring:** nine single-threaded training processes
  (seeds 7, 17, 27 × arms control, delayed, start). They start a minute
  apart, and each waits for 9 GB of available memory. Then at most 8
  single-threaded `inkrec` workers score.
- **Resuming:**
  - A trained arm and seed gets `models/m29/status/<seed>-<arm>` (its
    checkpoint hash).
  - A seed whose three arms are trained gets `models/m29/status/<seed>`,
    which `follow.sh` watches. It copies the seed back and checks the
    hashes.
  - After a restart, finished units are kept. An unfinished unit is
    deleted and trained again from its seed, which gives the same
    result.
  - Validation and test scoring resume the same way, per split.
- **Choice:** `run.sh` scores validation and freezes the choice with the
  committed rule. Then it scores test and writes
  `models/m29/outputs.sha256`.
- **Cleanup:** `cleanup.sh` stops only processes whose working directory
  is inside `~/inkcommons-m29`. It deletes the directory, then confirms
  that no such process is left.

## Disk

`stage.sh` keeps every index file, because the loaders check them all.
It stages only the ink each set is read for, and refuses more than 3 GB:

- training-only twins (M2.8 robust, M2.7b numeric, the M2.9 robust,
  numeric and special twins): train ink;
- evaluation-only sets (M2.8 broken, print, mouse and numeric evaluation,
  M2.9 digits, accents and shapes): valid and test ink;
- the tablet, special and PluColl corpora: everything;
- the LM: the 4-gram models, the lexicons and `run.json`.

On the host, the work directory also holds the run's Julia depot and the
two Rust artefacts. Outputs are small: checkpoints are about 1 MB each.
