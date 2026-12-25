# #388 phase 2 · Teacher filter of documents-v1

[ADR 0051](../../docs/adr/0051-synthetic-documents-with-a-teacher.md) (with Amendment 1) · [ADR 0054](../../docs/adr/0054-synthetic-documents-corpus.md) · [Issue #388](https://github.com/InkCommons/inkcommons-recognition/issues/388) · [phase 1 report](documents-v1.md) · 2026-12-25

**Synthetic ink only.** The filter read the rendered train and validation
lines of documents-v1. It never read the test split. No real ink was read.

## Corpus

M2.13 (#400) asks for at least 18,000 filtered train lines, so train was
grown from 600 to 3,600 documents.

- **Same corpus version:** documents-v1, written by `inksynth documents
  --train 3600 --population plucoll-train.json --render train,valid
  --source-commit 8fdcdd8…8662`, with the generator at that commit.
- **Unchanged parts:** document seeds depend only on the split and the
  index. Valid and test are therefore byte-identical to the 600-document
  run (test index `f6458ed0…6901`), and train documents 0–599 are an
  identical prefix.
- **Size:** 21,197 train lines and 450 valid lines.
- **Cost:** 19 s and a 1.9 GB peak on GEEKR9. The corpus takes 895 MB.

## Rule

- **Drop rule** (ADR 0051): a line is dropped only when both readers fail.
- **Failure:** a reader fails when its folded CER is above 0.2.
  - The CER is taken against the line text or its reading without
    crossed-out words, whichever is better.
  - Folding removes case, accents and punctuation, and spells out the
    ligatures œ and æ.
  - A teacher runaway counts as a failure: the token budget is hit, the
    reading is more than twice the truth length plus 10, or a 2–12
    character unit repeats 4 times or more.
- **M2.9** (internal reader): the preview model, `inkrec recognize` top-1
  without a language model, on each line's own InkML.
- **Teacher:** Qwen3-VL-4B-Instruct, pinned Q4_K_M GGUF, served by
  llama-server with one slot and a 2,048-token context. It reads each line
  image at temperature 0, with `max_tokens` = 16 + 2 × truth length.

**Gated reading** (Amendment 1, accepted on 2026-12-25). M2.9 reads every
line. The teacher reads:

- the lines M2.9 fails;
- a seeded audit sample of the others: fraction 0.1, seed 388,
  SHA-256 of `teacher-audit/<seed>/<document>/<line>`.

Valid was read in full. The decisions are those of a full read: on valid,
a full read and a 10 % audit kept and dropped the same lines.

**Normalisation fix.** The first train run spelled out no ligatures. Five
lines that both readers read correctly were dropped ("Cœur" read
"Coeur"). The fix also changed which lines M2.9 fails, and one of them
needed one more teacher reading. The final run drops 47 train lines. The
5 false drops are gone and none were added.

## Results

| Split | Lines | Dropped | Kept | Drop rate | Teacher fails | M2.9 fails | Teacher reads | Runaways |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| train | 21,197 | 47 | **21,150** | 0.22 % | 4.0 % (estimated) | 2.3 % | 2,575 | 0 |
| valid | 450 | 3 | 447 | 0.67 % | 5.8 % | 2.4 % | 450 | 0 |

Train by group. Teacher failure rates are exact on the lines M2.9 fails
and estimated from the 2,079 audit lines on the others:

| Group | Lines | Drop rate | Teacher fails | M2.9 fails | Audit lines |
| --- | ---: | ---: | ---: | ---: | ---: |
| content=heading | 3,000 | 0.7 % | 6.7 % | 8.7 % | 283 |
| content=paragraph | 7,200 | 0.1 % | 1.9 % | 0.6 % | 717 |
| content=list-item | 5,400 | 0.0 % | 0.8 % | 0.6 % | 541 |
| content=table-cell | 3,797 | 0.4 % | **9.1 %** | 3.1 % | 372 |
| content=margin-note | 1,800 | 0.3 % | 6.9 % | 2.3 % | 166 |
| content=with-crossing-out | 1,060 | 0.5 % | **10.8 %** | 2.3 % | 97 |
| language=fr | 10,586 | 0.2 % | 6.1 % | 2.0 % | 1,017 |
| language=en | 10,611 | 0.2 % | 1.9 % | 2.7 % | 1,062 |
| style=engine | 10,341 | 0.3 % | 2.8 % | 3.6 % | 1,042 |
| style=population | 10,856 | 0.2 % | 5.2 % | 1.1 % | 1,037 |
| engine hand anglaise | 1,988 | 0.4 % | 0.9 % | 5.5 % | 202 |
| engine hand ecole | 2,164 | 0.4 % | 2.7 % | 5.0 % | 197 |
| engine hand everyday | 2,107 | 0.2 % | 1.6 % | 2.7 % | 205 |
| engine hand manuscript | 2,085 | 0.3 % | 3.2 % | 3.8 % | 214 |
| engine hand traditionnelle | 1,997 | 0.1 % | 5.6 % | 1.0 % | 224 |
| template=lab-notes | 6,197 | 0.4 % | 7.0 % | 2.8 % | 615 |

The rulings range from 0.2 % to 0.3 % dropped. The other templates range
from 0.1 % to 0.2 %. The full tables are in `filter-train.json` and
`filter-valid.json`.

## Bias guard and visual audit

Two train groups have a teacher flag rate above twice the overall rate:
table cells and lines with a crossing-out. In valid, the flagged groups
are margin notes and lines with a crossing-out. As ADR 0051 requires, the
dropped lines (47 train, 3 valid) and 24 of the 80 audit lines that only
the teacher fails were looked at before the drops were kept.

- **Dropped lines** are mostly short single words with an ornate capital
  that reads as another letter:
  - P drawn close to R ("Pic", "Pity", "Pris");
  - F close to E ("Fils", "Fil");
  - I close to J ("Its", "Ill");
  - T close to C ("Tory", "Then").

  Single words are hard to judge: one wrong letter in a short word is
  already above 0.2. The rest are lines where both readers transcribe a
  crossed-out word instead of skipping it.
- **Teacher-only failures** have the same causes: the ornate F and P of
  the population writers, and invented text for crossed-out words. M2.9
  reads these lines, so they are kept.
- **Verdict:** no legible style is removed in bulk. The drop rate is at
  most 0.5 % in every flagged group, so the drops stand.
- **Generator issue:** the ornate capitals P, F, I and T of the school and
  population hands are ambiguous. This is a matter for the Cursive engine,
  not for the filter.

## Cost

On GEEKR9, in the shared InkCommons slice (CPUs 8–15, nice 19), with the
job capped at 4 GB:

| Step | Lines | Time |
| --- | ---: | --- |
| Generation of train 3,600 with valid and test | 21,647 | 19 s |
| M2.9 read-back | 21,647 | 6 min (0.017 s per line, process start included) |
| Teacher (gated train) | 2,575 | 1 h 42 min wall, 2.4 s mean, 2.2 s median, 3.6 s 90th percentile |
| Teacher (valid, full) | 450 | 13 min |
| Filter tables | 21,647 | under 1 min |
| Hub pack / verify | 75,921 shard members | 81 s (2.0 GB) / 45 s |

A full teacher read of train would take about 14 h. The gated read cuts
this by 8.2 times.

## Outputs

In `<OUT>/` for each split:

- `filtered-<split>.jsonl`: one row per line, with the verdict, the
  reason, whether the teacher was asked, audit membership and the
  readings;
- `filter-<split>.json`: the rule, the audit fraction and seed, and the
  group tables;
- `dropped-<split>.txt`: the dropped line ids, one per line, such as
  `train-00012-03` (M2.13 reads this);
- `audit-<split>.jsonl`: the sampled lines only the teacher fails, for
  the visual audit.

`ml/scripts/dataset_hub.jl pack` writes the Hub layout of ADR 0054 from
the corpus and these files: 1.1 GB, 56 files. `verify` checks every file
and every shard member. Nothing is uploaded before the maintainer's go.

## For phase 3

The pool of 21,150 kept train lines can feed the M2.13 document arms
(#400). Valid (447 kept lines) is for selection on synthetic documents.
The test split is read once per milestone through
`eval/readings/synthetic-documents.tsv`, and it is not read yet.
