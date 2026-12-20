# M8.12 scripts

Pre-registered by `eval/thresholds/m8.12.toml`; read that rule first.

Synthetic data (synthetic-only host, no private data):

- `generate.sh HOST [THREADS]` archives the clean `HEAD`, builds on the host
  and runs `generate-remote.sh` (nice 19, memory pause below 6 GiB): the
  20,000 pages of `data/synth/math-m812.toml` (grammar `inksynth-math-3`,
  vocabulary v2), c1's corpus (`math-m812-c1.toml`, grammar 1) and
  the V1n set (`math.toml` at the M8.12 engine), with pair features for the
  two training corpora;
- `fetch-generated.sh HOST LOCAL` fetches the corpus and features, checks
  their hashes, deletes the remote work directory and verifies it is gone.

Training (18 models: arms c1, v_new and v_mix, seeds 7, 8, 9, pairs then
context; v2 context models with `--extend-classes yes`, v_mix with
`--replay`) runs on the training host only,
with a kit modelled on `scripts/m811e/` (`stage.sh`, `launch.sh`, `run.sh`,
`watch.sh`, `fetch.sh`, `cleanup.sh`), added before START with the base
models the rule names.

Selection and every decision wait for the dev readings the rule lists.
