# M2.11 run kit

The rule is [`eval/thresholds/m2.11-plucoll.toml`](../../eval/thresholds/m2.11-plucoll.toml),
including amendment 1. The training driver is
[`ml/scripts/m2_11.jl`](../../ml/scripts/m2_11.jl) and the decision rule is
[`ml/scripts/m2_11_select.jl`](../../ml/scripts/m2_11_select.jl). Training
runs only on the training host that the maintainer arranges. These scripts
never open a remote connection: the maintainer copies the stage to the host
and copies the outputs back.

Every path is an argument, and no host name or private path appears in the
scripts:

- `STAGE` is a new local directory.
- `WORK` is where the maintainer puts that stage on the host.
- `LOCAL_OUT` is the local copy of `WORK/out`.

`WORK` must not contain spaces.

## Conditions on the host

- **CPUs and priority.** Every process of a step, including the watcher, runs at nice 19 on the CPUs of `M211_CPUS` (default `0-3`, applied with `taskset -c`). `run.sh` checks both from inside before it starts.
- **Memory cap.**
  - By default, each step runs in a transient user cgroup scope with `MemoryMax=6G` and `MemorySwapMax=0`. If the host's owner assigns a user slice, set `M211_SLICE` to its name: the scope is then created inside it, and the slice's own cap also applies. `run.sh` reads `memory.max` and `memory.swap.max` of its own cgroup and refuses to start unless they are 6 GiB and 0.
  - If the host has no user scope with the memory controller, `M211_CAP=ulimit` is the fallback. Every process then gets `ulimit -v` 6 GiB, and the watcher sends SIGTERM to the step's process group as soon as its resident memory exceeds 6 GiB or any of it is swapped out.
- **Watcher.** It pauses the step (SIGSTOP) while MemAvailable is below 6 GiB and resumes it above 8 GiB. It logs memory every 10 s to `WORK/logs/memory.log` and records each pause, resume and stop in `WORK/logs/watch.log`. It signals only the step's own process group.
- **Concurrency.** Each process is single-threaded: one Julia thread and one BLAS thread. At most 3 training processes run at 64 units and 2 at 128 units (3 if the dry run measured at most 1.8 GB peak RSS). Scoring runs 3 `inkrec` workers.
- **Data.** Only public and synthetic data is staged. There is no private ink, and the PluColl test ink is never staged (see "Data copied").
- **Toolchains.** The host needs:
  - Julia 1.13.3, the version of the tested `ml/Manifest.toml`;
  - stable Rust (rustup or a Nix shell; `env.sh` finds `cargo` either way) and a C linker;
  - `git`, `rsync`, `taskset` and `setsid --wait` (util-linux);
  - a systemd user session, for the cgroup cap.

  `env.sh` keeps the Julia depot, the Cargo home and every cache inside `WORK`.

## Steps

| # | Where | Command |
| --- | --- | --- |
| 1 | local | `scripts/m211/stage.sh STAGE MAIN_CHECKOUT M28_CHECKOUT M29_CHECKOUT` |
| 2 | maintainer | copy `STAGE/` to `WORK/` on the host, for example `rsync -a STAGE/ HOST:WORK/` |
| 3 | host | `cd WORK/repo`, then run `scripts/m211/launch.sh STEP` for `limits`, `build`, `dry`, `phase1` and `score1`, in order |
| 4 | local | copy `WORK/out/` to `LOCAL_OUT/`, then `scripts/m211/verify.sh LOCAL_OUT` and `julia --project=ml ml/scripts/m2_11_select.jl phase1 LOCAL_OUT/scores/phase1 phase1.json` |
| 5 | host | `scripts/m211/launch.sh phase2`, then `scripts/m211/launch.sh score2` |
| 6 | local | copy back and verify, measure the budget (below), then `julia --project=ml ml/scripts/m2_11_select.jl phase2 LOCAL_OUT/scores/phase2 phase2.json --budget BUDGET/budget.json` |
| 7 | host | `scripts/m211/launch.sh decoding LABEL SEED`, with the winner and best seed from `phase2.json` |
| 8 | local | copy back and verify, then `julia --project=ml ml/scripts/m2_11_select.jl decoding LOCAL_OUT/scores/phase2 decoding.json --eligible plain,lm06` |
| 9 | local, on the maintainer's signal only | `scripts/m211/run.sh LOCAL_OUT test CANDIDATE_DIR DECODING M29_DIR M28_DIR M210_DIR`, then `julia --project=ml ml/scripts/m2_11_select.jl test LOCAL_OUT/scores/test test.json --budget BUDGET/budget.json` |
| 10 | host | `cd && bash WORK/repo/scripts/m211/cleanup.sh WORK DIGEST`, with `DIGEST` from the last `verify.sh` |

### Running a step on the host

Start a long step detached, from `WORK/repo`:

```bash
setsid nohup scripts/m211/launch.sh phase1 > ../launch.log 2>&1 < /dev/null &
```

Each step does the following:

- It checks the limits and every staged input (`inputs.sha256`, no ink outside `data/generated`, no private path).
- It resumes from `WORK/out/status` after an interruption: run the same command again.
- It ends by rewriting `WORK/out/outputs.sha256`.

Progress is in `WORK/out/progress.log`. To stop a step:

```bash
kill -TERM -- -$(awk '$1 == "pgid" { print $2 }' WORK/pids)
```

### What the steps do

- **`limits`** checks the limits and the staged inputs and writes nothing else.
- **`build`** compiles `inkrec` and the preprocessing library (`cargo -j4`) and instantiates the Julia environment. It records the versions and hashes in `out/platform.log`.
- **`dry`** runs seed 27 only. It takes one update of each phase 1 arm and of W128 on the 32 longest samples of epoch 1, one process at a time. It records peak RSS (`out/dry-rss.tsv`) and the epoch's sample ids.
- **`phase1`** trains the 12 units: arms C, S, A and SA × seeds 7, 17 and 27, each from the M2.9 delayed checkpoint of its seed. `m2_11.jl` checks the start hash against the rule.
- **`score1`** reads every checkpoint and the three M2.9 delayed checkpoints (`base`):
  - the dev (PluColl sessions `valid/en`, shipped decoder);
  - the synthetic guards (`scripts/m29-score.sh valid`, which also reports PluColl valid session 1).

  It then writes the phase 1 choice to `out/scores/phase1/choice.json`.
- **`phase2`** continues the phase 1 winner of each seed for epochs 7–12: at 64 units (`W64`) and widened to 128 units (`W128`, `widen_model`, seed 211).
- **`score2`** reads the dev and guards of base, W64 and W128.
- **`decoding`** reads the dev with the four `[decoding]` arms. TTA is eligible only if the browser module exposes it before the test reading. Until then, use `--eligible plain,lm06`.
- **`test`** is the single test reading. It refuses to run without PluColl test ink, so it cannot run on the training host, and it refuses a second reading.

### Browser budget (step 6)

On a local machine, never on the training host:

1. Run `./scripts/build-wasm.sh PKG`.
2. Run `scripts/m211/budget.sh PKG CORPUS BUDGET models/m29/27/delayed LOCAL_OUT/runs/27/W128 MAX`.

The inputs are as follows:

- `CORPUS` is the synthetic M3.3 workload corpus (`eval/reports/m3.3-wasm-budget.md`).
- `MAX` is the raw size of `recognizer.wasm` built from main at START, plus 1 % (floor), as amendment 1 sets it.
- Every W128 seed has the same shape and cost, so one seed is enough.

Exit code 3 means the baseline itself missed the live budget: the measurement is void. Repeat it on an idle machine.

## Data copied

The data is public or synthetic only. `stage.sh` copies:

- **PluColl NLUK v1** (CC BY 4.0, Zenodo 7894283, approved 2026-12-17): `data/generated/plucoll`, as converted, because its manifest is pinned. Only the train and valid ink is copied; every index is copied.
- **PluColl sessions view** (same deposit and licence): `data/generated/plucoll-sessions`, `train/en` and `valid/en`.
- **Synthetic corpora** (inkcommons-synthetic, MIT):
  - `m24c/tablet` and `m24c/nluk.txt`;
  - `m26b/special`;
  - `m27b/numeric` (train ink);
  - `m28/robust` (train ink);
  - `m28/{broken,print,mouse,numeric-eval}` (valid and test ink);
  - `m29/{robust,numeric,special}` (train ink);
  - `m29/{digits,accents,shapes}` (valid and test ink).
- **Models:**
  - `models/m24c/lm`: the M2.4c 4-gram language models and lexicons. Their texts exclude the NLUK spellings.
  - `models/m29/{7,17,27}/delayed`: the M2.9 delayed checkpoints, trained on the data above.
- **Repository:** a clean clone of the tested commit with `ml/Manifest.toml`.

`stage.sh` refuses any path under `inkcommons-private` or `captures`, any ink outside `data/generated` other than the committed synthetic fixtures, PluColl test ink, and more than 3 GB. The stage is about 2.1 GB. The host then needs about 3 GB more for the Julia depot, Cargo and the build.

## Cleanup

`cleanup.sh` deletes `WORK` only if the `DIGEST` printed by `verify.sh` equals the SHA-256 of `WORK/out/outputs.sha256`, so nothing is deleted before its copy is checked. Before deleting, it stops every process whose working directory is inside `WORK` and every `m211-*` user scope. After deleting, it confirms that none is left.
