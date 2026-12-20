# M8.12 scripts

Pre-registered by `eval/thresholds/m8.12.toml`; read that rule first.

Synthetic data (synthetic-only host, no private data):

- `generate.sh HOST [THREADS]` archives the clean `HEAD`, builds on the host
  and runs `generate-remote.sh` (nice 19, memory pause below 6 GiB): the
  20,000 pages of `data/synth/math-m812.toml` (grammar `inksynth-math-3`,
  vocabulary v2), c1's corpus (`math-m812-c1.toml`, grammar 1), the order
  corpus (`math-m812-order.toml`, amendment 1: math-m812 with half the
  lines written in another order) and the V1n set (`math.toml` at the M8.12
  engine), with pair features for the three training corpora;
- `fetch-generated.sh HOST LOCAL` fetches the corpus and features, checks
  their hashes, deletes the remote work directory and verifies it is gone.

Replay features for v_mix (synthetic-only host):

- `generate-replay.sh HOST [THREADS]` rebuilds `math-realism-v1-pairs`, the
  old-layout features M8.11d was trained on, at recognition commit 9728689
  (M8.11, engine d594bb49), and checks the corpus manifest (prefix
  `e9d555f1`) and the features manifest (SHA-256 `9c5867ad...`, rule
  `[replay]`); `generate-replay.sh --fetch HOST LOCAL` fetches the features,
  checks the hash again and deletes the remote directory. Not needed if a
  copy with that hash is found.

Training (24 models: arms c1, v_new, v_mix and v_order, seeds 7, 8, 9,
pairs then context) runs on the training host only, in two stages (the
3 GB stage ceiling): c1, v_new and v_mix (`jobs.tsv`), then v_order
(`stage.sh --order`, `jobs-order.tsv`) after the first stage is fetched
and cleaned up:

- `stage.sh STAGE V2 C1 REPLAY REAL INIT` checks every input against the
  rule (grammar, vocabulary, engine pin, replay hash, v1 class prefix) and
  copies features and the base models of seeds 7, 8, 9 into `STAGE`
  (refuses ink, private paths and more than 3 GB);
  `stage.sh --order STAGE ORDER C1 REPLAY REAL INIT` stages the order
  corpus's features as the second stage;
- `launch.sh HOST STAGE` sends the stage and the clean `HEAD`, builds and
  starts `run.sh` (`jobs.tsv`: kind, arm, seed; two jobs at a time, 3
  threads each, nice 19). Every arm: 5 epochs from the M8.11d r05 model of
  its seed, rate 0.0002, real share 0.05; v2 context models with
  `--extend-classes yes`; v_mix with `--replay REPLAY --replay-share 0.25`;
- `watch.sh HOST`, `fetch.sh HOST [models/m8.12]` (checks each model's
  hash), `cleanup.sh HOST` (deletes the remote work directory).

Selection: `scripts/m8.12.sh` (see its header) builds P3 with lists 1 to 5
left out (`inkrec math-prior ... --exclude-held-out-and-diagnostic`), reads
the synthetic sets and the real dev set R, and runs
`ml/scripts/m8_12_select.jl` (statistics of `ml/scripts/noise.jl`). No test
split is read by these scripts.
