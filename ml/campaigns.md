# Seeded line-reader training

Use a terminal in a Git checkout. You need stable Rust, Julia 1.10 or later,
Git, curl and just. The first setup downloads build dependencies and the two
[public M2.10 files](../docs/models/m2.10-preview.md) from their pinned Hub
revision. It checks SHA-256 before using either file. To use a local copy,
put both files in `models/m2.10-preview/` before setup. A damaged file stops
setup and training. Move it aside before trying again.

```sh
just train-setup
just train random 1 smoke
just train
```

Setup builds the native tools and instantiates the Julia project. Repeat
setup after switching source revisions. Training runs locally with one Julia
worker and one BLAS thread. It requires no network, language model, API key,
agent, handwriting collection or external orchestration.

## Reproduce a run or start a series

```sh
just train 42                # one reproducible experiment
just train random 3          # three fresh seeds in sequence
just train 42 3              # seeds 42, 43 and 44
just train 42 1 smoke        # pipeline check only
```

The first argument defaults to `random`. Julia draws a starting seed from
the OS and prints the replay command before generating ink. The count is
1–32. Each seed is an unsigned 32-bit integer without wraparound. It drives
both the synthetic draw and training shuffle. Every candidate starts from
the same frozen public checkpoint. Runs never continue another seed's
updates. To distribute work manually, use disjoint seed ranges on each
machine. Keep the Git commit, local Julia manifest, binaries and hardware
fixed when comparing replays. Floating-point results can differ across hosts.

## What changes

The standard profile generates 2,000 French and English examples using the
M2.9 robust settings, with varied handwriting and delayed marks. The smoke
profile generates 40. The generator assigns base hands to separate splits.
Training opens only the synthetic train and validation indexes. It checks
writer separation and removes exact validation strings from training.
The generator also writes its usual synthetic test split, left unread by
the trainer. No volunteer captures or official test sets are opened.

The standard run fine-tunes the trajectory reader for two epochs with
batches of 32, Adam at 0.00005 and gradient norm clipping at 5. Smoke uses
one epoch. Both retain the final epoch. Compare each candidate with M2.10
on the same validation ink using greedy CTC decoding and Rust strict
character error rate (CER). A positive gain in percentage points means
fewer edits per 100 reference characters. Every seed changes validation
ink too, so compare paired gains. The mean is descriptive. These trials
do not measure the effect of a different decoder or bimodal fusion.

## Local results

Every invocation reserves a new ignored folder in `models/campaigns/`.

- `plan.json` records the seeds and settings. `inputs.json` records the
  commit and hashes of the runtime, manifest files and starting weights.
- Each seed folder holds a corpus manifest, baseline predictions,
  `candidate/run.json`, the exported candidate and its alphabet, score
  tables and `result.json`. Keep the entire folder for an audit.
- `complete.json` appears only after every seed succeeds. It lists all
  paired scores and the mean gain. Incomplete runs remain separate and
  fail the command. No previous weights are overwritten.

This is exploratory synthetic validation. Repeated draws can share text,
hands and prior training material. Choosing the largest gain among many
draws can overstate improvement. Keep every result, including regressions.
Even a gain of 0.25 points does not trigger publication. Follow the
[improvement protocol](../docs/adr/0041-improvement-protocol.md) for a
separate registered comparison, consent checks, independent confirmation
and browser budgets.
