# M2.12 run kit

The rule is [`eval/thresholds/m2.12-styles.toml`](../../eval/thresholds/m2.12-styles.toml)
and the plan [`eval/reports/m2.12-plan.md`](../../eval/reports/m2.12-plan.md).

- **Training driver:** [`ml/scripts/m2_12.jl`](../../ml/scripts/m2_12.jl).
- **Decision rule:** [`ml/scripts/m2_12_select.jl`](../../ml/scripts/m2_12_select.jl).
- **Pools:** `data/synth/m212/`, with the style sampler and its coherence checks
  ([`docs/data/style-sampler.md`](../../docs/data/style-sampler.md)).

The scripts never open a remote connection: the operator copies the stage to
the training host and copies the outputs back. Every path is an argument:

- `STAGE` is a new local directory.
- `WORK` is where the operator puts that stage on the host. It must not
  contain spaces.
- `LOCAL_OUT` is the local copy of `WORK/out`.

The kit reuses four M2.11 scripts unchanged:

- `scripts/m211/env.sh`: toolchains and caches inside `WORK`, one thread
  everywhere;
- `scripts/m211/watch.sh`: the memory watcher;
- `scripts/m211/verify.sh`: checks a local copy of the outputs;
- `scripts/m211/budget.sh`: the browser budget.

## Conditions on the host

- **Scopes.** Every process of a step, and the watcher, runs in a transient
  user scope inside the slice `M212_SLICE` (default `inkcommons.slice`). Each
  runs under `taskset -c M212_CPUS` (default `8-15`) and `nice -n 19`.
- **Memory cap.** The step's scope has `MemoryMax=9.5G` and
  `MemorySwapMax=0`, inside the slice's own cap (10G). `run.sh` checks the
  cap, the CPUs and the priority from inside before it starts.
- **Watcher.** It pauses the step while MemAvailable is below 6 GiB and
  resumes it above 8 GiB. A training process starts only when MemAvailable
  is at least 8 GiB.
- **Concurrency.** Training runs min(3, 9.0 GB / the largest peak RSS the
  dry run measured) processes at once. Each process uses one Julia thread
  and one or two BLAS threads (`out/blas.txt`, from the dry run). Pools and
  scoring use 4 workers.
- **Toolchains.** Julia 1.13 (the version of the tested `ml/Manifest.toml`),
  stable Rust and a C linker, `git`, `rsync`, `taskset`, `setsid --wait` and
  a systemd user session. A temporary Nix shell without GC roots works, for
  example `nix shell nixpkgs#julia-bin nixpkgs#cargo nixpkgs#rustc nixpkgs#gcc`.
- **Files.** Everything stays inside `WORK`.

## Steps

| # | Where | Command |
| --- | --- | --- |
| 1 | local | `scripts/m212/stage.sh STAGE MAIN_CHECKOUT M28_CHECKOUT M29_CHECKOUT M211_RUNS VIEWS POPULATION` |
| 2 | operator | copy `STAGE/` to `WORK/` on the host |
| 3 | host | from `WORK/repo`, `scripts/m212/launch.sh STEP` for `limits`, `build`, `pools`, `dry` and `train`, in order |
| 4 | host | `scripts/m212/launch.sh score lm06` (the decoding M2.11 chose, amendment 1 of the rule) |
| 5 | local | copy `WORK/out/` to `LOCAL_OUT/`, then run `scripts/m211/verify.sh LOCAL_OUT` and read `LOCAL_OUT/scores/choice.json` |
| 6 | local | measure the browser budget of the candidate (`scripts/m211/budget.sh`, as in the M2.11 kit) |
| 7 | local, on the maintainer's signal only | `scripts/m212/run.sh LOCAL_OUT test CANDIDATE_DIR M211_DIR M29_DIR`, then `julia --project=ml ml/scripts/m2_12_select.jl test LOCAL_OUT/scores test.json --budget BUDGET/budget.json` |
| 8 | host | `cd && bash WORK/repo/scripts/m212/cleanup.sh WORK DIGEST`, with `DIGEST` from the last `verify.sh` |

### Running a step on the host

Start a step detached, from `WORK/repo`:

```bash
setsid nohup scripts/m212/launch.sh train > ../launch.log 2>&1 < /dev/null &
```

Every step checks the limits and the staged inputs. Run the same command
again to resume after an interruption: finished units are kept
(`WORK/out/status`). Each step ends by rewriting `WORK/out/outputs.sha256`.
Progress is in `WORK/out/progress.log`. To stop a step:

```bash
kill -TERM -- -$(awk '$1 == "pgid" { print $2 }' WORK/pids)
```

### What the steps do

- **`limits`** checks the limits and the staged inputs and records the start
  hashes. It writes nothing else.
- **`build`** compiles `inkrec`, `inksynth` and the preprocessing library
  (`cargo -j4`), instantiates the Julia environment, and records the
  versions and hashes in `out/platform.log`.
- **`pools`** generates the four pools of `[pools]` into
  `data/generated/m212`, 18,000 samples each and 4,000 for the school pool.
  Every sample passes the `[coherence]` checks, read back with the M2.9
  delayed checkpoint of seed 27. The manifests and index hashes go to
  `out/pools`; the ink never leaves the host.
- **`dry`** runs seed 27, arms C-SA and PR-SA. For each, it times updates on
  the 32 longest samples with 1 and with 2 BLAS threads, one process at a
  time. Peak RSS and timings go to `out/dry-rss.tsv`. `out/blas.txt` is 2
  only if both arms update at least 1.25× faster with 2 threads.
- **`train`** trains the 15 units: 5 arms × seeds 7, 17 and 27, each from
  the start checkpoint of its arm and seed (M2.9 delayed; for I-SA, the
  M2.11 SA checkpoint). The driver checks the start hash against the rule, the
  pools (seed, style source, population file, letter forms, coherence
  thresholds, read-back model, at most 1 % fallbacks), their pairing by id
  and text, and the NLUK and held-out exclusions. It fails closed on any
  mismatch.
- **`score lm06`** reads base (the M2.9 delayed checkpoints) and the 15
  checkpoints, then writes the choice to `out/scores/choice.json`, with the
  coherence rejection rate per arm. It reads:
  - valid-cross (the selection view, `plucoll-m212` valid) with lm06;
  - valid-rep with lm06, reported only;
  - the school pool's valid split, shipped decoder;
  - the synthetic guards (`scripts/m29-score.sh valid`, which also reports
    PluColl valid session 1).
- **`test`** is the single test reading:
  - It refuses to run without PluColl test ink (NLUK v1 and test-late), so
    it cannot run on the training host. It also refuses a second reading
    and a test-late view other than the rule's.
  - It generates the school pool again locally and checks it against the
    host's index hashes.
  - It reads test-late (the verdict) and the NLUK v1 test (continuity) with
    the candidate (lm06), M2.9 (shipped decoder) and the M2.11 candidate
    (lm06), and the synthetic test views.

## Data copied

The data is public or synthetic only. `stage.sh` copies the M2.11 inputs
(see `scripts/m211/README.md`, "Data copied"), and adds:

- the start checkpoints of amendment 1: M2.9 delayed to
  `models/m212-start/{7,17,27}` and the M2.11 SA checkpoints to
  `models/m212-start-sa/{7,17,27}`;
- the valid split of the M2.12 views (valid-cross), to
  `data/generated/plucoll-m212`;
- the population file, to `data/generated/m212/population.json`. It holds
  pooled values over groups of at least five PluColl training writers and
  no per-writer value; `stage.sh` refuses any other file.

There is no private ink, no maintainer profile and no PluColl test ink.

## Cleanup

`cleanup.sh` deletes `WORK` only if the `DIGEST` printed by `verify.sh`
equals the SHA-256 of `WORK/out/outputs.sha256`. Before deleting, it stops
every process whose working directory is inside `WORK` and every `m212-*`
user scope. After deleting, it confirms that none is left.
