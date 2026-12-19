# M2.10 run on WULFENIX

Rule: [`eval/thresholds/m2.10-real.toml`](../../eval/thresholds/m2.10-real.toml),
committed before training. WULFENIX only, with the maintainer's go; GEEKR9
never receives private ink. One run at a time on the host.

Conditions: at most 10 threads, everything at nice 19. Start only with at
least 12 GiB MemAvailable. The watcher pauses the run (SIGSTOP on its process
group) when any of these holds: MemAvailable below 6 GiB, PSI full avg10 at
1 % or more, a `nixbld*` process, a 1-minute load above 16, or a live process
of another run (`OTHER_PIDS`, default `~/inkcommons-m811e/pids`). Stage at most
3 GB. Resumable: finished jobs and scores are skipped. The Converix agent and
the VMs are never touched.

Private ink: only the writer directory of `writer.sh` (the maintainer's own
captures routed to training with the note "M2.10") goes to the host, for this
run only. The held-out line dev and test never leave the maintainer's machine.

| Step | Where | Command |
| --- | --- | --- |
| 1. Gather the real ink (counts only) | local | `scripts/m210/writer.sh ~/inkcommons-private/runs/m2.10/writer` |
| 2. Stage | local | `scripts/m210/stage.sh STAGE WRITER ~/.cache/inkcommons/models/m2.9-preview MAIN_CHECKOUT` |
| 3. Check the host, then copy | local | `ssh scelles@wulfenix.home 'free -g; df -h ~'`, then `rsync -a STAGE/ scelles@wulfenix.home:inkcommons-m210/` |
| 4. Start the watcher, then the run | WULFENIX | below |
| 5. Copy back and verify | local | `scripts/m210/fetch.sh scelles@wulfenix.home models/m2.10` |
| 6. Delete and verify | local | `scripts/m210/cleanup.sh scelles@wulfenix.home CAPTURE_ID...` |

Step 4, from `~/inkcommons-m210` (the same two commands resume after a
shutdown):

```bash
nice -n 19 setsid ./watch.sh > watch.out 2>&1 < /dev/null &
cd repo
nice -n 19 setsid scripts/m210/run.sh >> ../run.log 2>&1 < /dev/null &
```

`run.sh` builds the tools, generates the synthetic corpora, trains the 12 jobs
of `jobs.tsv` (at most 5 at once) and scores the synthetic guard. To stop
everything: `kill -TERM -- -$(awk '$1 == "pgid" {print $2}' ~/inkcommons-m210/pids)`.

## Selection on the line-heldout dev (local only)

Once the maintainer has written the dev (`?set=line-heldout`) and it is
filed by inkinbox, on the maintainer's machine only:

```bash
r=~/inkcommons-private/runs/m2.10/read   # dirs/<name>: model, alphabet, lm/ (m2.9-preview LMs + fr.lex, en.lex)
inkinbox read-lines DEV_ID $r/dev.jsonl base=$r/dirs/base f00-7=$r/dirs/f00-7 ...   # 13 models
julia --project=ml ml/scripts/m2_10_select.jl $r/dev.jsonl ~/inkcommons-private/runs/m2.10/models/scores $r/selection.json
```

`read-lines` uses the site decoder and each prompt's output type, reads each
line with the four decoding arms in one pass (plain; open lexicon `lm/LANG.lex`,
penalty 5, text output only; TTA with the default stretches and shears, pool
4; both), and writes private readings; `m2_10_select.jl` applies the rule
(guard, category and numbers limits, ties to fewer changes) on plain
decoding, then the [decoding] rule on the selected checkpoint, and writes
aggregates only. The lexicons are the M2.4c `fr.lex` and `en.lex`. The test
capture needs `--read-test-once`: one reading, on the maintainer's signal.
