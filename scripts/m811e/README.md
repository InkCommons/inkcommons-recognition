# M8.11e scripts

Pre-registered by `eval/thresholds/m8.11e.toml`; read that rule first.

Synthetic data (synthetic-only host, no private data):

- `generate.sh HOST [THREADS]` archives the clean `HEAD`, builds on the host
  and runs `generate-remote.sh` (nice 19, memory pause below 6 GiB);
- `fetch-generated.sh HOST LOCAL` fetches the corpus and features, checks
  their hashes, deletes the remote work directory and verifies it is gone.

Training (training host only; the two private evaluation captures may be
staged there for this run, nothing else private):

- `stage.sh` builds the stage (at most 3 GB, no LaTeX, JSONL, InkML or zip);
- `launch.sh` copies it and starts `run.sh`, which runs `jobs.tsv` (three
  arms by three seeds, pairs then context) resumably under `env.sh` limits;
- `watch.sh` pauses on memory, pressure, load or a system build;
- `fetch.sh` copies checkpoints back and checks hashes;
- `cleanup.sh` deletes the remote copy and verifies the deletion.

Selection: `scripts/m8.11e.sh` (dev readings, steps 1 to 5) and
`ml/scripts/m8_11e_select.jl`; report `eval/reports/m8.11e-coverage.md`.
