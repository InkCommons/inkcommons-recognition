# M8.11f: LaTeX priors from formula text and a fine-tuned language model

The rules are in [`eval/thresholds/m8.11f-latex-prior.toml`](../../eval/thresholds/m8.11f-latex-prior.toml),
committed before any training or evaluation. The sources were accepted by
the maintainer in [ADR 0022](../../docs/adr/0022-mathematical-expressions-scope.md#3-data-and-licences)
and each one is entered in `data/formulas.toml` (`[[formulas]]`). Nothing here
touches handwriting: the remote host only ever receives public formula text.

## Local: sources, corpora, priors, dev

| Step | Command |
| --- | --- |
| 1. Fetch the sources (raw files under `data/raw/formulas/`, ignored) | `scripts/m811f/fetch.sh grammar`, `math`, `textbooks`, `arxiv`, `wikipedia`, `qa` |
| 2. Formula candidates of each source | `scripts/m811f/fetch.sh candidates` |
| 3. Canonical corpora per source and per variant, held-out lists removed | `MATH_V4=... scripts/m8.11f.sh corpus` |
| 4. Remote fine-tuning and sampling | below |
| 5. Canonical samples, priors, dev readings, selection | `scripts/m8.11f.sh samples`, `priors`, `dev`, `select` |

`fetch.sh` never fetches a non-commercial source. Each source keeps a
`FETCH.tsv` with the URL, date and SHA-256 of what was downloaded. The
textbooks are read at the last repository commits whose collections are all
CC BY 4.0 (the first editions); the script checks this again.

## Remote: fine-tuning on GEEKR9

The host is shared and runs virtual machines. Terms agreed with its owner:

- nice 19 for every process, a dedicated work directory `~/latex-prior`;
- at most 10 threads, and only while no VM runs and MemAvailable is at
  least 12 GiB; otherwise at most 4 threads and 6 GB of RAM;
- pause (`kill -STOP`) when MemAvailable drops below 6 GiB;
- resumable checkpoints, results copied back, the work directory deleted at
  the end and the deletion verified.

`watch.sh` enforces this. When the thread mode must change, it stops the
Julia process, and `run.sh` restarts that step from its checkpoint in the
right mode. `touch ~/latex-prior/HOLD` keeps the run paused until the file
is removed.

| Step | Where | Command |
| --- | --- | --- |
| 1. Stage the repository and the two corpora (no ink, under 3 GB) | local | `scripts/m811f/stage.sh STAGE data/generated/formulas/permissive.txt data/generated/formulas/bysa.txt` |
| 2. Copy it, start the watcher, then the run (Julia from a Nix shell) | local | `scripts/m811f/launch.sh geekr9.home STAGE` |
| 3. Copy back run.json, training logs and samples, checked against `outputs.sha256` | local | `scripts/m811f/collect.sh geekr9.home` |
| 4. Delete the remote work directory and verify | local | `scripts/m811f/cleanup.sh geekr9.home` |

### Splitting the run over two hosts (as done for M8.11f)

`launch.sh` passes these variables on to the host:

| Variable | Effect | Used on WULFENIX |
| --- | --- | --- |
| `VARIANTS` | Variants run on this host | `bysa` |
| `STRICT=1` | The watcher also pauses the job while PSI memory `full avg10` ≥ 1 %, a nixbld process runs, or the load is above 16 (WULFENIX terms) | yes |
| `CPUS` | CPU list, one thread per physical core | `0,2,4,6,8,10,12,14` |
| `JULIA_FROM=path` | Use the host's own Julia rather than the Nix shell; there, Julia 1.13 was 2.6 times faster than the Nix `julia-bin` 1.12 | yes |

Collect each host into its own directory, for example
`collect.sh HOST models/m8.11f-HOST`, then copy each variant into
`models/m8.11f/<variant>/`.

`run.sh` downloads the base model at the revision pinned in
`data/models.toml` and checks the hashes, trains one model per variant
(the permissive model sees only permissive text), then draws 30,000
samples from each. The fine-tuned weights stay on the host and are deleted
by `cleanup.sh`: only samples and logs come back, and nothing goes to the
Hub.
