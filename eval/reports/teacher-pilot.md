# Teacher pilot: an independent reader of synthetic handwriting

Task: [#388](https://github.com/InkCommons/inkcommons-recognition/issues/388) ·
Design: [ADR 0051, accepted](../../docs/adr/0051-synthetic-documents-with-a-teacher.md) ·
Scripts: [`scripts/teacher-pilot/`](../../scripts/teacher-pilot/) and [`ml/scripts/teacher_pilot.jl`](../../ml/scripts/teacher_pilot.jl) ·
2026-12-25

**All results are synthetic.** No real ink was read. These figures are
not real-page error rates and select no model.

## Question

Can a teacher that does not depend on our models read rendered synthetic
ink well enough to do two jobs?

- **Role (b): a filter.** Flag synthetic documents that are illegible or
  unrealistic, compared against the known truth.
- **Role (c), later: pseudo-labels.** Supply labels on unlabeled real ink
  where it agrees with our model.

## Result in short

- **The teacher reads clean synthetic ink better than M2.9.** Qwen3-VL-4B
  (Q4) on CPU, from images only, reached these CERs:
  - engine lines: 0.7 % (M2.9 read-back: 2.2 %);
  - population lines: 2.1 % capped (M2.9: 2.1 %);
  - 8-line pages read whole: 2.1 % (M2.9 with the true line split: 2.0 %).

  Its WER is about a third of M2.9's: M2.9 splits words with false spaces.
- **French is its weak side:** 2.6 % capped CER, against 0.8 % in English.
  It drops or adds accents and replaces rare words with common ones
  (*mouchard* read as *mouchoir*, *Cochepaille* as *Cachepaille*).
- **One runaway in 440 images.** A line looped on "est-il mort," to
  33 times the truth length. It accounts for most of the uncapped
  population CER (23.8 %). A guard is needed: a token limit set from the
  truth length, and a flag when the reading is longer than twice the truth.
- **It is too lenient to filter alone.** On 100 deliberately degraded
  "stress" lines, its language prior makes it read ink that M2.9 cannot.
  Sometimes it writes a fluent sentence that is not there: "She regretted
  to inform you." for *She negligently calls him back.* At a folded CER
  above 0.1 it flags 50 % of the stress lines, against 3.7 % of normal
  lines. M2.9 flags 90 % against 2.5 %.
- **Agreement is a precise pseudo-label filter on synthetic ink.** The two
  readers gave identical readings on 215 of 440 images (49 %), and all 215
  were exactly right. When they disagreed, the teacher was exactly right
  on 128 images and M2.9 on 33. On stress lines they almost never agree
  (1 of 100).

**Answer.** For role (b), the teacher is strong enough as a check that a
document can be read. Use it with the runaway guard and with a second
signal. On its own it would keep some illegible ink (see Recommendations).
For role (c), "teacher and M2.9 agree" was right every time on synthetic
ink, so it is a credible gate. How well it carries over to real ink is not
measured here.

## Setup

| | |
|---|---|
| Inputs | `inksynth images`, clean capture. Generator 0.1.0, engine `5861803`, `main` at `cfa4594`. Commands in [`generate.sh`](../../scripts/teacher-pilot/generate.sh) |
| Engine lines | 200 single lines, default writer prior, 10 hands × 20, plain paper, French and English half each, seed 9101 |
| Population lines | 200 single lines, writers from the PluColl training-writer population (M2.12 pool P, publishable, at least 5 writers per group), seed 9102 |
| Pages | 40 pages of 8 lines with population writers, 20 on Seyès and 20 on lined paper (seeds 9103, 9104). Layout drawn from a hand-made synthetic layout population ([`teacher_pilot.jl`](../../ml/scripts/teacher_pilot.jl) `layout`) that varies spacing, margin drift, baseline bow, word offsets and size drift |
| Stress lines | 100 lines from the random writer prior pushed to the engine's bounds (variation, jitter, shape jitter, tight letters), seed 9105. A probe of the filter, not a realistic population |
| Coherence filter | **Off.** The M2.12 config's `[coherence]` section rejects writers by the M2.9 read-back, which would bias this comparison. The pilot removes it |
| Teacher | Qwen3-VL-4B-Instruct (approved teacher `qwen3-vl-4b-instruct`, Apache-2.0). Q4_K_M GGUF and Q8_0 vision projector from the publisher's repository, revision `1cd86af`, in `data/models.toml`. Served by llama.cpp 1.2.0, CPU only, 8 threads, temperature 0, image only (no truth, ink or mask). Client and prompt: [`teacher_pilot.jl`](../../ml/scripts/teacher_pilot.jl) `teacher` |
| Our reader | M2.9 preview, `inkrec recognize` top-1 on each line's source InkML, no language model ([`teacher_pilot.jl`](../../ml/scripts/teacher_pilot.jl) `read-m29`). On pages it reads line by line with the true segmentation, so it gets help the teacher does not |
| Scoring | [`teacher_pilot.jl`](../../ml/scripts/teacher_pilot.jl) `score`: pooled edit distance over truth length (NFC, spaces squeezed). *Folded*: lowercase, no accents or punctuation. *Capped*: each image's errors capped at its truth length |
| Machine | Remote training host, threads 8–15, nice 19, one memory-capped scope (peak about 2.9 GB). Synthetic data only. Everything deleted after the run |

## Results

CER and WER over pooled truth length. "Exact" is the share of images read
with no error.

| Set | Images | M2.9 CER | M2.9 WER | M2.9 exact | Teacher CER | Teacher CER capped | Teacher WER | Teacher exact |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Engine lines | 200 | 2.2 % | 10.4 % | 61 % | 0.7 % | 0.7 % | 2.8 % | 88 % |
| Population lines | 200 | 2.1 % | 15.8 % | 62 % | 23.8 % | 2.1 % | 23.5 % | 80 % |
| Pages (8 lines) | 40 | 2.0 % | 14.4 % | 10 % | 2.1 % | 2.1 % | 7.2 % | 18 % |
| English, all | 220 | 1.9 % | 11.8 % | 60 % | 0.8 % | 0.8 % | 2.6 % | 87 % |
| French, all | 220 | 2.3 % | 15.7 % | 53 % | 14.2 % | 2.6 % | 19.0 % | 69 % |
| **All** | 440 | 2.1 % | 13.7 % | 56 % | 7.8 % | 1.7 % | 10.5 % | 78 % |
| Stress lines | 100 | 26.1 % | 71.6 % | 4 % | 18.3 % | 18.3 % | 32.7 % | 26 % |

The population-line and French figures include the single runaway line.
The capped column limits its weight.

### By hand

Capped CER on lines (20 lines per cell). Population writers are grouped
by the school hand they start from.

| Hand | Engine: M2.9 | Engine: teacher | Population: M2.9 | Population: teacher |
|---|---:|---:|---:|---:|
| anglaise | 3.9 % | 0.0 % | 3.7 % | 1.0 % |
| anglaise-1900 | 2.2 % | 0.6 % | 2.6 % | 1.6 % |
| connected | 1.0 % | 0.7 % | 1.6 % | 1.1 % |
| ecole | 2.7 % | 0.2 % | 2.6 % | 0.8 % |
| eduscol-2013-a | 1.3 % | 0.7 % | 1.4 % | 2.9 % |
| eduscol-2013-b | 1.3 % | 0.2 % | 2.4 % | 7.0 % (runaway) |
| everyday | 2.1 % | 0.0 % | 1.4 % | 2.3 % |
| manuscript | 3.9 % | 2.5 % | 0.9 % | 1.8 % |
| ronde | 2.5 % | 1.9 % | 2.0 % | 1.0 % |
| traditionnelle | 1.1 % | 0.6 % | 2.0 % | 1.4 % |

Pages: Seyès 1.8 % teacher and 2.2 % M2.9; lined 2.4 % teacher and 1.8 %
M2.9. With two pages per hand and ruling, the by-hand page figures are too
small to report.

### As a filter

Share of images flagged when the folded CER is above a threshold. A good
filter flags few normal images and many stress lines.

| Threshold | Teacher: normal lines | Teacher: pages | Teacher: stress | M2.9: normal lines | M2.9: pages | M2.9: stress |
|---:|---:|---:|---:|---:|---:|---:|
| 0.05 | 8.0 % | 5.0 % | 63 % | 14.2 % | 5.0 % | 95 % |
| 0.10 | 3.7 % | 2.5 % | 50 % | 2.5 % | 0.0 % | 90 % |
| 0.20 | 0.5 % | 0.0 % | 31 % | 0.3 % | 0.0 % | 60 % |
| 0.30 | 0.5 % | 0.0 % | 24 % | 0.0 % | 0.0 % | 34 % |

M2.9 separates degraded ink better than the teacher. Some degraded lines
are probably still legible to a person, and some are not: the pilot has
no human judgement of legibility. The teacher's language prior is the
reason it reads more of the stress set, and also the reason it sometimes
writes fluent text that is not on the page.

### Agreement

| Set | Identical readings | CER where identical | Disagreements: teacher exact | Disagreements: M2.9 exact |
|---|---:|---:|---:|---:|
| Lines | 214 of 400 | 0.0 % | 122 | 30 |
| Pages | 1 of 40 | 0.0 % | 6 | 3 |
| Stress lines | 1 of 100 | 0.0 % | 25 | 3 |

On whole pages, an identical 8-line reading is rare, so pseudo-labels and
disagreement rates should be counted per line.

### Cost

Median 2.3 s per line (90th percentile 13.8 s, when other jobs shared the
threads) and 9.9 s per page, on 8 CPU threads. Peak memory was about
2.9 GB with one slot, a 2,048-token context and no prompt cache. The first
run used the server defaults (4 slots, prompt cache in RAM). It passed the
job's 4 GB cap and was stopped by the memory limit. It was resumed with
the settings in [`teacher-job.sh`](../../scripts/teacher-pilot/teacher-job.sh).
At this speed, 10,000 lines take about 6 to 7 hours on one 8-thread share.

## Teacher shortlist

Licences were read on the official pages on 2026-12-25. Weights must allow
commercial use and training on their outputs (data policy rules 4 and 6).
Only approved entries in `data/models.toml` run.

| Model | Licence of the weights | Status | Size, CPU | Languages | Maths | Notes |
|---|---|---|---|---|---|---|
| Qwen3-VL-4B-Instruct | Apache-2.0 | approved (2026-12-19) | 4.4B; Q4 GGUF 2.5 GB, CPU via llama.cpp | multilingual; fr and en measured here | not measured | **Used in this pilot.** Training data not disclosed |
| Qwen3-VL-8B-Instruct | Apache-2.0 | approved | 8.8B; Q4 about 5 GB | multilingual | not measured | Does not fit a 4 GB job; second pass for disagreements |
| Gemma 4 E4B instruct | Apache-2.0 | approved | 8B total; Q4_0 GGUF 4.6 GB | multilingual | not measured | Does not fit a 4 GB job. The best independent second family when a larger share is available |
| PP-OCRv5 recognition (server, latin mobile; ONNX route) | Apache-2.0 in card metadata only; no licence file in the weights repositories (re-checked 2026-12-25) | **candidate**: commercial use not clearly stated for the weights | small (latin ONNX about 7.5 MB), CPU without PaddlePaddle | server card: Chinese, English, Japanese; the latin model covers French and Dutch | no | Fastest independent line reader. Needs line boxes (the generator has them). Handwriting measured by the publisher for Chinese and English only |
| PP-DocLayout_plus-L | Apache-2.0 in card metadata only; no licence file (re-checked 2026-12-25) | **candidate**, same reason | CPU | n/a | formula regions | A layout check of documents. Trained on printed pages |
| PaddleOCR-VL | Apache-2.0, standard licence file in the weights repository (re-checked 2026-12-25) | **approved** (2026-12-25) | 0.9B | 109 languages | yes (formulas, tables) | Handwriting named on the card. No CPU speed published |
| GOT-OCR-2.0 | Apache-2.0 in metadata only; upstream README shows a CC BY-NC 4.0 data badge (re-checked 2026-12-25) | **candidate**: commercial use not clearly allowed | 0.6B | languages not listed | LaTeX output | Handwriting not mentioned |
| Internal teacher: M2.12 I-SA with TTA, M8.16 maths | project MIT | ours | small, CPU | fr, en | M8.16 | A second signal only: not independent. TTA in the recogniser is still in progress |
| TrOCR handwritten | MIT (base); no licence on the large card | **rejected** (2026-12-25) | 0.3B | English | no | Fine-tuned on IAM, which is non-commercial |
| Qwen2.5-VL-3B | Qwen Research License | rejected (2026-12-19) | | | | Non-commercial |
| olmOCR | Apache-2.0 | rejected (2026-12-19) | | | | Training labels under a proprietary provider's terms |
| SmolDocling-256M | metadata CDLA-Permissive-2.0, card Apache-2.0 | not added | 0.3B | English only | yes | The two licences conflict and it is English only |

A second teacher was not run. Both alternatives approved at the time were
larger than the 4 GB job cap, and the new candidates were not yet approved.
After the pilot, on 2026-12-25, the maintainer approved PaddleOCR-VL
(0.9B), which is small enough for a second teacher run.

## Recommendations for ADR 0051

1. **Filter rule, role (b).**
   - Flag a line when the teacher's folded CER is above 0.2, or when the
     reading is more than twice as long as the truth (runaway). At 0.2,
     0.5 % of normal lines are flagged.
   - Drop a line only when both readers fail at 0.2. In the pilot (raw
     CER) that drops 29 of 100 stress lines and 1 of 400 normal lines.
   - When M2.9 alone fails, keep the line: it is a training signal, not
     garbage.
   - When the teacher alone fails, send the line to the visual audit.
   - Freeze the thresholds on a development sample before any training
     use. These pilot numbers come from a single run.
2. **The teacher reads lines, not whole pages**, using the generator's line
   boxes. Per-line readings make the flags and agreements usable, and a
   line is cheaper to read again after a runaway.
3. **Generation settings.** Set the token limit from the truth length and
   keep temperature 0. Use one llama-server slot without the prompt cache.
4. **Before any training use**, run a person's legibility check on a sample
   of stress and flagged lines. The pilot cannot tell whether the teacher
   or M2.9 is closer to a human reader on degraded ink.
5. **Maths was not tested.** The pilot has no formula pages. Maths
   documents need either a measured approved teacher or the internal M8.16
   reader (ADR 0051, section 2).
6. **Role (c)** stays design only. Agreement held on synthetic ink (215 of
   215 identical readings were exact), but real ink can mislead both
   readers in the same way, so it needs its own measured calibration and a
   separate maintainer go.

## Reproduce

On a machine with Rust, Julia (the `ml` project, or any environment with JSON) and llama.cpp, from a fresh directory.
The generation step runs from the repository root (`src`):

```sh
cargo build --locked --release -p inkcommons-synth -p inkcommons-eval
sh scripts/teacher-pilot/generate.sh ../target/release POPULATION.json ../data
julia --project=ml ml/scripts/teacher_pilot.jl read-m29 ../target/release/inkrec M2.9/model.safetensors ../data ../out/m29.jsonl
# models/: the two GGUF files above, checked against data/models.toml
DATA=data OUT=qwen3vl4b sh src/scripts/teacher-pilot/teacher-job.sh
julia --project=src/ml src/ml/scripts/teacher_pilot.jl score data out/m29.jsonl out/qwen3vl4b.jsonl out/score.json
```

`POPULATION.json` is the M2.12 PluColl training-writer population file
([style sampler](../../docs/data/style-sampler.md)). The stress lines come
from the last block of `generate.sh`, into `../data-stress`.

The pilot first ran with equivalent Python scripts, which the repository
does not allow (AGENTS.md rule 7). The Julia port was checked against that
run on the regenerated corpus. Generation is deterministic, the M2.9
read-backs are identical (540 of 540), the scores are identical in all 65
groups, and four teacher readings repeated through the Julia client match
the pilot.
