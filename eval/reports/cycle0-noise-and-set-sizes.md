# Cycle 0: noise of the current sets and the set sizes to aim for

Protocol: [ADR 0041](../../docs/adr/0041-improvement-protocol.md), cycle 0.
Tool: [`ml/scripts/noise.jl`](../../ml/scripts/noise.jl), tested on
synthetic tables only (`ml/test/noise.jl`). No model was trained or run: every
number below is computed from readings that were already stored. The line
test half was not read again. The maths set 4 test half was not opened.

**Single writer.** Every real line and formula here was written by the
maintainer, who also wrote the real training ink. Nothing here measures
the variation between writers.

## Method

- **Per-sample errors.** `noise.jl line-errors` turns the stored
  `inkinbox read-lines` rows into one row per reading: edit distance and
  reference length after the strict normalisation of
  `ml/scripts/m2_10_select.jl`. Maths rows come from the token edits of
  `inkinbox analyse` or the `label_errors` column of
  `inkrec score-math --per-file`. These per-sample tables stay in private
  storage. Only the aggregates below are published.
- **Single-model CER.** Lines (or writers, `--cluster`) are resampled with
  replacement: 10,000 draws, seed 20261220, 95 % percentile interval.
- **Difference between two models.** Paired resampling. Each draw takes the
  same lines for both models. The table also gives the linearised standard
  error (SE) of the difference and the **minimum detectable difference**
  (MDD = 2.80 × SE): the true difference that a 95 % interval excludes
  from zero with 80 % probability at this set size.
- **Formula rates.** Exact two-sided sign test on the formulas where the
  two models disagree; Wilson 95 % intervals for single rates.
- **Between-seed spread.** Mean, standard deviation and range of the dev
  CER over the three seeds of each arm.
- **Set sizes.** Lines are drawn from the observed per-line paired
  differences, centred on zero and shifted to the target difference. The
  set size is then increased until the 95 % interval excludes zero in
  80 % of 2,000 simulated sets. An analytic check scales the SE by
  1/√N. Formula sizes come from simulating the sign test (4,000 sets) for
  a given share of discordant formulas.

## Inputs

| Set | Items | Models | Device |
| --- | --- | --- | --- |
| Line-heldout dev (M2.10) | 40 lines, 8 per category, 500 characters | M2.9 base and 12 checkpoints (4 arms × 3 seeds), final epoch, 4 decodings; epochs 1–5 too | Pen tablet without screen |
| Line-heldout test (M2.10) | 40 lines, 8 per category, 510 characters | M2.9 base and r30-7, 4 decodings; read once by M2.10 | Pen tablet without screen |
| Maths set 2 dev (M8.11 / M8.11d dev list v2) | 40 formulas | M8.11 preview, with and without the 0.25 prior | As recorded in the capture |
| Maths list 2 dev and set 4 dev half (M8.11e selection) | 40 + 20 formulas | M8.11c, M8.11d × 3 seeds, n00 / n05 / n15 × 3 seeds, prior P2 0.25 | As recorded in each capture |

The test manifest of the line-heldout set said "stylus on screen". The
maintainer has confirmed that the test was written with the same pen
tablet without screen as the dev. The label is being corrected separately.
Dev and test therefore differ in prompts and in writing session, not in
device.

## Lines

### CER per model, dev, plain decoding

| Model | Dev CER | 95 % interval |
| --- | ---: | --- |
| base (M2.9) | 18.2 | 13.4–24.5 |
| f00-7 / -17 / -27 | 16.8 / 17.0 / 18.2 | 12.5–22.4 / 12.5–23.0 / 13.7–24.2 |
| r05-7 / -17 / -27 | 12.4 / 11.6 / 12.2 | 8.6–17.2 / 8.0–16.5 / 8.4–16.7 |
| r15-7 / -17 / -27 | 10.0 / 10.6 / 11.6 | 6.8–14.0 / 7.0–15.2 / 8.6–15.0 |
| r30-7 / -17 / -27 | 8.8 / 9.8 / 10.0 | 5.7–12.9 / 6.7–14.0 / 6.4–14.6 |

With 40 lines, the interval of one model is about ±4 to ±6 points wide.

### CER per model, test (stored single reading)

| Model | Plain | TTA | Lexicon | Lexicon + TTA |
| --- | --- | --- | --- | --- |
| base | 32.8 (23.1–42.1) | 31.6 (22.0–40.9) | 32.6 (22.9–41.8) | 31.4 (21.3–41.4) |
| r30-7 | 23.3 (12.4–33.8) | 22.9 (12.2–33.2) | 22.0 (10.8–32.6) | 21.6 (11.0–32.0) |

### Paired difference r30-7 − base

| Set | Decodings | Difference | 95 % interval | SE | MDD (80 %) |
| --- | --- | ---: | --- | ---: | ---: |
| Dev | plain − plain | −9.4 | −13.9 to −5.9 | 2.0 | 5.6 |
| Dev | TTA − TTA | −9.4 | −13.8 to −6.1 | 1.9 | 5.4 |
| Dev | TTA − plain (as selected) | −10.8 | −15.2 to −7.4 | 2.0 | 5.5 |
| Test | plain − plain | −9.4 | −13.6 to −6.0 | 1.9 | 5.4 |
| Test | TTA − TTA | −8.6 | −12.7 to −5.5 | 1.8 | 5.1 |
| Test | TTA − plain (as selected) | −9.8 | −14.0 to −6.3 | 2.0 | 5.5 |

The gain of r30-7 over M2.9 is clearly outside the noise on both halves,
and its size is the same on dev and test (about 9.5 points). Note that
the MDD of about 5.5 points is the sensitivity of the current sets for a
change as large as this one. For two close models it is smaller (next
section).

Per category, plain decoding, 8 lines each (difference, 95 % interval):

| Category | Dev | Test |
| --- | --- | --- |
| Letters | 0.0 (−8.8 to 8.4) | −3.3 (−15.4 to 6.7) |
| Words | −8.5 (−15.4 to −2.5) | −6.1 (−11.4 to −1.4) |
| Sentences | −5.7 (−8.3 to −2.4) | −5.2 (−8.8 to −1.5) |
| Numbers | −6.3 (−9.6 to −3.2) | −15.2 (−21.2 to −8.2) |
| Symbols | −35.6 (−53.9 to −16.9) | −26.2 (−39.4 to −12.9) |

Letters (30–32 characters per half) cannot show any difference: one
character is 3 points, and the interval is ±8 to ±15 points wide.

Single-model category CER intervals with 8 lines are between ±3 and ±26
points wide (for example base letters, test: 36.7, 14.7–66.7).

### Between-seed spread (dev, final epoch)

| Arm | Plain: mean (SD, range) | TTA | Lexicon | Lexicon + TTA |
| --- | --- | --- | --- | --- |
| f00 | 17.3 (0.8, 1.4) | 15.5 (0.6, 1.2) | 18.3 (0.6, 1.2) | 15.7 (0.5, 1.0) |
| r05 | 12.1 (0.4, 0.8) | 10.2 (0.0, 0.0) | 12.4 (0.7, 1.4) | 10.3 (0.4, 0.8) |
| r15 | 10.7 (0.8, 1.6) | 8.3 (0.1, 0.2) | 10.9 (1.0, 2.0) | 8.6 (0.4, 0.8) |
| r30 | 9.5 (0.6, 1.2) | 7.9 (0.8, 1.4) | 9.9 (0.3, 0.6) | 8.0 (0.4, 0.8) |

Earlier epochs (plain) have SDs between 0.4 and 1.8 points (largest at
epoch 1). None of the 12 seed pairs within an arm differs significantly:
the paired intervals are about ±2 points wide (SE 0.9–1.3, MDD 2.5–3.7).
The control f00-7 against base, −1.4 (−4.4 to 1.5), is not significant
either. The f00 arm's 0.87-point mean gain in M2.10 is within the
between-seed spread.

**Reading.** On the current dev, the seed-to-seed SD is 0.4–0.8 points and
the paired MDD between two close models is about 2.5 points. A difference
between arms below about 1.5 points (twice the seed SD) is not a result.

### Dev → test gap

Both models lose about 14.5 points from dev to test (M2.9 18.2 → 32.8,
r30-7 8.8 → 23.3, plain). This is not a device change. The test half was
written with the same pen tablet.

| Model, plain | Gap (test − dev) | 95 % interval (unpaired resampling) |
| --- | ---: | --- |
| base, all lines | +14.6 | +3.5 to +25.0 |
| r30-7, all lines | +14.5 | +3.3 to +25.3 |
| base, sentences | +24.9 | +7.7 to +40.4 |
| r30-7, sentences | +25.3 | +6.1 to +42.0 |
| base, words / numbers / letters / symbols | +0.2 / +11.4 / +21.0 / −16.3 | intervals include 0 except numbers (+0.3 to +24.3) |

As a whole, the gap is larger than line-to-line noise. It is concentrated
in one place. Four consecutive test sentence lines (the first four of
that category) are read at 49–66 % CER by **both** models. The other four
test sentences are read at 0–16 %, like the dev. With those four lines set
aside:

| Model, plain | Dev | Test without the 4 lines | Gap | 95 % interval |
| --- | ---: | ---: | ---: | --- |
| base | 18.2 | 22.5 | +4.3 | −3.7 to +12.5 |
| r30-7 | 8.8 | 10.4 | +1.6 | −4.0 to +7.6 |
| base, sentences | 12.9 | 13.6 | +0.7 | −4.8 to +6.2 |

What remains is compatible with noise. The cause of the four failing lines
is not known yet. The prompts differ, and so does the writing session.
Something specific to those lines is also possible, such as line boxes or
segmentation. A private look at the ink is needed. The failures hit both
models equally, so they do not change the paired comparison.

## Formulas

### Maths set 2 dev (stored M8.11 preview readings)

Two readings of the same 40 formulas: the M8.11 preview without and with
the 0.25 prior. Errors are token edits of the first candidate.

| Within k | Without prior | With prior | Fixed | Broken | Sign test p |
| --- | --- | --- | ---: | ---: | ---: |
| exact | 2 / 40 = 5.0 % (1.4–16.5) | 3 / 40 = 7.5 % (2.6–19.9) | 1 | 0 | 1.0 |
| ≤ 1 | 8 / 40 = 20.0 % (10.5–34.8) | 10 / 40 = 25.0 % (14.2–40.2) | 2 | 0 | 0.50 |
| ≤ 2 | 14 / 40 = 35.0 % (22.1–50.5) | 16 / 40 = 40.0 % (26.3–55.4) | 3 | 1 | 0.63 |

With 40 formulas, a single rate has a Wilson interval of about ±12 to
±15 points. Two close variants disagree on 10 % of the formulas within
2 errors. M8.11d against M8.11c on the same list
([report](m8.11d-real.md)) disagreed on at least 40 %.

### Maths set 4 dev (M8.11e)

Stored M8.11e selection readings (prior P2 at 0.25): list 2 dev (the same
40 formulas as set 2) and the set 4 dev half (u01–u20, 20 formulas),
60 formulas in all. The models are M8.11c, the three seeds of M8.11d and
the three seeds of each M8.11e arm (n00, n05, n15). Errors are label-graph
errors (`inkrec score-math --per-file`, `label_errors`). A wrong structure
counts as beyond every k. The set 4 test half was not opened.

Between-seed spread (60 formulas; one formula is 1.7 points):

| Arm | Within 2 errors: mean (SD, range) | Exact: mean (SD) | Set 4 dev only (20), within 2: mean (SD) |
| --- | --- | --- | --- |
| M8.11d | 51.1 (2.5, 5.0) | 25.6 (3.5) | 41.7 (7.6) |
| n00 | 31.7 (3.3, 6.7) | 9.4 (1.9) | 33.3 (2.9) |
| n05 | 47.2 (1.0, 1.7) | 23.9 (1.0) | 51.7 (5.8) |
| n15 | 53.3 (1.7, 3.3) | 28.9 (4.2) | 53.3 (7.6) |

A single within-2 rate near 50 % on 60 formulas has a Wilson interval of
about ±12 points (for example 32 / 60: 40.9–65.4). On the 20 set 4
formulas the interval is about ±20 points (10 / 20: 29.9–70.1).

Paired comparisons on the 60 formulas (within 2 errors):

| Comparison | Discordant | Fixed | Broken | Sign test p |
| --- | ---: | ---: | ---: | ---: |
| M8.11d − M8.11c (seed 7) | 26.7 % | 14 | 2 | 0.004 |
| n15 − n00 (seed 7) | 26.7 % | 15 | 1 | 0.001 |
| n00 − M8.11d (seed 7) | 21.7 % | 0 | 13 | < 0.001 |
| n15 − M8.11d, seeds 7 / 8 / 9 | 21.7 / 16.7 / 21.7 % | 7 / 6 / 7 | 6 / 4 / 6 | 1.0 / 0.75 / 1.0 |
| n05 − M8.11d (seed 7) | 15.0 % | 3 | 6 | 0.51 |
| n15 − n05 (seed 7) | 13.3 % | 6 | 2 | 0.29 |
| Two seeds of one arm (12 pairs) | 10.0–18.3 % | | | all ≥ 0.34 |

Large changes (real ink or not) stand out with 60 formulas. The 1–2
formula differences between n15 and M8.11d are below the seed-to-seed
disagreement: two seeds of one arm disagree on 10–18 % of the formulas.
These readings are aggregated here only to measure noise. The M8.11e
decision itself is reported by its own selection under its frozen rule.

### Formula counts for a sign test at 80 % power

The power depends on the share of formulas where the two models
disagree. Observed within-2 shares: 10 % for two decodings of one
model (set 2), 10–18 % for two seeds of one arm, 15–22 % for neighbouring
arms and 22–27 % for large changes (M8.11e readings). In the M8.11d
report, M8.11d gained 16 formulas net on 40 over M8.11c, so at least
40 % disagreed.

| Discordant share | +5 points | +10 points |
| --- | ---: | ---: |
| 10 % | 400 | 80 |
| 20 % | 800 | 200 |
| 30 % | > 800 | 300 |
| 50 % | > 800 | 400 |

At the current 60 dev formulas (40 on list 2, 20 on set 4), power is
below 50 % for +10 points at a 20 % discordant share, and below 10 % for
+5 points at any share. As the protocol states, a significant sign test
needs at least 6 fixed and none broken.

## Set sizes

### Minimum detectable difference now

| Comparison (dev, 40 lines) | SE | MDD (80 %) |
| --- | ---: | ---: |
| Two very different models (r30-7 − base) | 2.0 | 5.6 |
| Control against base (f00-7 − base) | 1.5 | 4.2 |
| Two arms close together (r15-7 − r30-7) | 0.8 | 2.3 |
| Two seeds of one arm (r30-7 − r30-17) | 0.9 | 2.6 |
| Two decodings of one model (TTA − plain) | 0.8 | 2.2 |

### Lines for 80 % power (one writer, simulation; analytic in brackets)

| Comparison | 2-point difference | 5-point difference |
| --- | ---: | ---: |
| r30-7 − base, dev | 400 (312) | 80 (50) |
| r30-7 − base, test | 320 (289) | 80 (47) |
| f00-7 − base, dev | 200 (181) | 40 (29) |
| r15-7 − r30-7, dev | 80 (55) | 40 (9) |
| r30-7 − r30-17, dev | 80 (70) | 40 (12) |
| TTA − plain, dev | 80 (50) | 40 (8) |

Per category (lines of that category, range over the comparisons above;
the upper end is r30-7 − base). These come from only 8 observed lines per
category, so they are rough:

| Category | 2 points | 5 points |
| --- | ---: | ---: |
| Sentences | 32–80 | 8–16 |
| Numbers | 40–160 | 8–32 |
| Words | 160–200 | 8–32 |
| Letters | 320 to > 640 | 60–160 |
| Symbols | 60 to > 640 | 16–240 |

Letters and symbols are short lines with few characters each, so their
CER moves in large steps. A 2-point threshold on them is not realistic.

### Writers: what one writer cannot tell

With several writers, the writer becomes the unit (ADR 0041, section 2.4).
The SE of a paired difference is then about
√(σ_w² / W + σ_l² / (W · m)) for W writers of m lines each. Here σ_w is
the SD of the true difference between writers, and σ_l is the per-line
spread. This data gives σ_l (about 12.6 points per line for r30-7 − base,
about 5 to 6 points for close models). **It cannot give σ_w, since there is
only one writer.** The table below therefore rests on assumed values of
σ_w, not on measurements. It shows the writers needed for 80 % power with
m = 40 lines each, taking σ_l = 12.6 (the large-change case):

| Assumed σ_w | 2-point difference | 5-point difference |
| --- | ---: | ---: |
| 1 point | 10 | 2 |
| 2 points | 16 | 3 |
| 4 points | 40 | 7 |

These counts use a normal approximation, which is optimistic for so few
writers. The ADR's first target of 10–20 held-out writers detects a
5-point difference even if writers differ widely (σ_w up to about
4 points). It detects a 2-point difference only if writers differ little
(σ_w up to about 2 points). The first multi-writer evaluation (cycle 3)
should measure σ_w and revise this table.

## Recommendations

These recommendations refine the ADR's decision 2. They do not decide
anything.

1. **Line dev and test halves:** at least **80 lines per category
   (400 lines per half)**. That detects a 2-point overall difference
   between any two models seen here, and a 5-point difference per category
   for sentences, numbers and words. Letters and symbols get thresholds in
   numbers of errors, or are pooled into one "short items" category of at
   least 160 lines. As an interim step, 40 lines per category (200 per
   half) detect a 2-point difference between close models and 5 points
   between any.
2. **Formula dev and test halves:** at least **200 formulas per half**,
   which detects +10 points of "within 2 errors" at the observed
   discordant share of about 20 %. Seeds disagree on 10–18 % of the
   formulas, so a difference of 1 or 2 formulas between arms is not a
   result at any set size. Detecting +5 points needs 400 to 800. Until
   then, formula thresholds are written as fixed-minus-broken counts with
   the exact sign test (at least 6 fixed and none broken).
3. **Writers:** keep **10–20 held-out writers** as the first target, each
   writing at least 40 lines (or 20 formulas) per half. Do not choose
   between 10 and 20 until σ_w is measured. With σ_w ≤ 2 points, 10
   writers suffice for 5 points, and about 16 are needed for 2 points;
   with σ_w = 4 points, 2 points would need about 40.
4. **Seeds:** keep 3 seeds. Arm differences below **1.5 points** (twice
   the observed seed SD) are not reported as results, whatever the
   interval.
5. **Contributor path lists:** 80 prompts per category and per half
   (400 dev and 400 test prompts), served so that each contributor's
   sessions of about 40 lines spread evenly over categories and halves.
   The test prompts stay out of training and of the language model
   (ADR 0041, section 2.6).

## Limits

- One writer, who also wrote the training ink. Every interval measures
  the variation between lines and seeds for this hand, not between
  writers.
- Dev and test are small (40 lines, 8 per category; 40 and 20 formulas).
  Per-category set sizes rest on 8 observed lines and are rough.
- The paired-difference noise depends on how different the two models
  are. The sizes above take the largest observed noise.
- The resampling intervals treat lines as independent. Writing sessions
  and pages add a correlation they ignore. The test's four failing lines
  show that a session-level effect can be large.
- Maths errors of set 2 are token edits of LaTeX readings, not label-graph
  errors. The M8.11e readings use label-graph errors. Their rates are not directly
  comparable.
- Julia's random streams may change between Julia versions. The manifest
  of each output records the version (1.13.3 here).

## Reproduction

```sh
J="julia --project=ml ml/scripts/noise.jl"
$J line-errors READ/dev.jsonl PRIVATE/lines-dev.tsv
$J line-errors READ/test.jsonl PRIVATE/lines-test.tsv
$J cer PRIVATE/lines-dev.tsv --where decoding=plain --by model
$J paired PRIVATE/lines-dev.tsv --a model=r30-7,decoding=plain --b model=base,decoding=plain --by category
$J seeds PRIVATE/lines-dev.tsv --where decoding=plain
$J power-lines PRIVATE/lines-dev.tsv --a model=r30-7,decoding=plain --b model=base,decoding=plain --by category
$J formula-errors-analysis ANALYSIS/results.json PRIVATE/formulas-set2.tsv
$J sign PRIVATE/formulas-set2.tsv --a model=m8.11-math-preview --b model=m8.11-math-preview+prior-0.25
$J formula-errors n15-7 PER_FILE.tsv PRIVATE/formulas-l4.tsv   # once per model, one table per list
$J sign PRIVATE/formulas-l4.tsv --a model=m8.11d-7 --b model=n15-7 --k 0,2
$J power-formulas --discordant 0.1,0.2,0.3,0.5 --deltas 5,10 --sims 4000
```

`READ` is the M2.10 private reading directory. `PRIVATE` is the private
cycle 0 directory, which holds the per-sample tables, the JSON outputs
with their manifests, and the drivers for the power, gap and paired formula tables. None
of them is in this repository. Every run uses 10,000 draws and seed
20261220. Simulations use 2,000 sets for lines and 4,000 for formulas.
Light scoring only: one Julia thread, `nice 19`.
