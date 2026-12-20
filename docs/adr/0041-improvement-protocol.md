# 0041 · Scientific improvement protocol: cursive generation and recognition

- Status: accepted (2026-12-20, maintainer decision)
- Date: 2026-12-20 (proposed and accepted)
- Scope: rules registered after this ADR. Rules already registered under
  [eval/thresholds](../../eval/thresholds/) keep their frozen wording, and
  runs in progress under them are judged by them.

## Context

InkCommons improves two things at once: the cursive generator (letters,
words, formulas) and the handwriting recogniser (text lines, numbers,
maths, physics and chemistry formulas). Each run so far has registered its
own rule before training (`eval/thresholds/*.toml`), read its test once and
reported aggregates. That practice works, but each rule reinvents its
statistics, and recent runs met the same limits:

- dev and test sets of a few dozen lines or formulas, where one character
  or one formula moves a category by several points;
- a category threshold finer than the smallest possible change (M2.10,
  amendment 1);
- a single writer, who is also the training writer;
- dev and test written with different devices.

This ADR sets one protocol for both sides: how a change is judged an
improvement, which data decides, and which statistics are used. Cycle 0
(section 9) measures the noise of the existing sets and gives the set sizes
the next cycles should aim for.

## Decision

### 0. Purpose and principles

The protocol decides whether a change improves InkCommons, for:

- **generation** of cursive handwriting (letters, words, formulas);
- **recognition** of handwriting (text lines, numbers, maths, physics and
  chemistry formulas).

Four principles:

1. **A measure decides, not an impression.** Each change targets one
   primary measure, chosen before the experiment.
2. **The rule comes before the result.** Measure, thresholds and arms are
   registered before any training (`eval/thresholds/*.toml`, already the
   practice).
3. **The test is read once**, on the selected candidate.
4. **Both sides share one loop.** A better generator is first a generator
   that makes real ink read better.

### 1. Questions and measures

#### 1.1 Generation

| Code | Question | Measure | Tool |
| --- | --- | --- | --- |
| G1 | Does the trace follow the school model and our conventions? | Share of conventions covered by a geometric test, and pass rate | Engine tests |
| G1b | Does a reader judge a change better? | Blind before/after preference | Paired review sheet |
| G2 | Does the gesture look like a real hand's? | Synthetic-to-real gap on gesture quantities | Script outside the repository, aggregates |
| G3 | Do synthetic traces make real ink read better? | Error on real ink of a model trained on synthetic ink only | Reduced training |

**G1, conventions.** Each written convention becomes a test: round x, ⩽
rather than ≦, one form per symbol, lower integral bound at the foot of the
sign, plain capitals as tall as digits, space around =, space before a
unit, space after a function name, space before the differential. A
convention without a test is a debt and is listed as such.

**G1b, blind review.** For each formula, the old and the new rendering are
shown side by side, the side drawn at random, without labels. The reviewer
answers "left", "right" or "same". The review covers the whole targeted
category, plus a random sample of the other categories to catch
regressions. Decision by sign test (section 3.3).

**G2, gesture quantities.** Measured the same way on synthetic and on real
ink:

- strokes per symbol, stroke order and direction;
- speed profile (number of peaks, speed-curvature relation);
- pen-up durations;
- slant, x-height / ascender / descender ratio;
- letter and word spacing, baseline drift;
- pressure, when the device reports it.

Two summaries: the gap per quantity (distance between distributions), and
the score of a "real or synthetic" classifier evaluated on writers it has
not seen. The closer this classifier is to chance, the better.

**G3, usefulness.** A reduced model, at a fixed budget, is trained on the
synthetic ink of each generator variant only, then read on the real dev
ink. The reduced model is validated once: its ranking of at least three
variants must match the full model's.

#### 1.2 Recognition

| Code | Object | Primary measure | Secondary measures |
| --- | --- | --- | --- |
| R1 | Text lines and numbers | Character error rate | Exact lines, word error rate, correct reading within the top 5 |
| R2 | Formulas | Share of formulas within 2 errors | Exact, within 1 error, structure score, share of syntactically valid first candidates, correct reading within the top 5 |
| R3 | Robustness | The same, per stratum | Size, slant, speed, device, writer profile (section 2.3) |
| R4 | Cost | Size and reading time in the browser | Existing budgets |

Each measure is given per **category**, per **domain** (maths, physics,
chemistry, control engineering), per **device** and per **vocabulary
version**. A formula with a symbol outside the vocabulary is counted
separately: it is not a reading error.

#### 1.3 One primary measure per experiment

One measure decides. The others are described and act as guards (no
regression beyond a margin fixed in advance).

### 2. Data

#### 2.1 Sources and roles

| Source | Training | Development | Test |
| --- | --- | --- | --- |
| Synthetic ink from the engine | yes | guard | guard |
| The maintainer's ink | yes | diagnosis | no, once other writers exist (decision 1) |
| Ink of adult contributors, according to their choices | yes if ticked | yes | yes |

While the maintainer is the only writer, every result carries the mention
"single writer": it mixes real progress and adaptation to one hand.

#### 2.2 Split by writer, at reception

A contributor belongs to one group only. The group is computed at reception
from a keyed hash of their address (provided by the consent register),
before anyone looks at the traces. No line of a test writer ever enters
training.

#### 2.3 Strata

Each set is balanced, or at least described, by: device (stylus on screen,
pen tablet without screen, finger), domain, category, language. The dev and
test halves of one series are written **with the same device**, or both
devices appear in both halves.

*Amendment of 2026-12-20, writing culture
([ADR 0042](0042-writer-profile.md)).* Sets are also described by the
writer profile: the language and the country in which writers learned to
write, and their writing hand, each with "not stated" and "not asked" as
groups of their own. R3 gives errors per profile group only for groups of
at least 5 writers; smaller groups are merged into "other", and an
"other" under 5 is reported as "fewer than 5". The profile describes and
stratifies; it never selects writers and is not a model input. Writers
stay assigned to groups by the keyed hash of section 2.2, never by
profile.

#### 2.4 Sizes and precision

Precision of a proportion measured on n items (95 % interval, proportion
near 50 %, worst case):

| n | Interval half-width |
| --- | --- |
| 20 | ± 22 points |
| 100 | ± 10 points |
| 400 | ± 5 points |

To compare two models on the same formulas, only the formulas where they
differ count. A difference is significant at 5 % only from **6 formulas
fixed and none broken** (exact sign test; 5 against 0 gives p = 0.06).

For lines, errors cluster by line and by writer: precision is measured by
resampling (section 3.3), not per character. With several writers, the
unit is the writer: ten writers give a wide interval, and the report says
so.

Cycle 0 (section 9) measures these intervals on the existing captures and
sets the size of the next sets.

#### 2.5 Lifetime of a dev set

Each selection wears the dev set. After a fixed number of selections
(5, decision 4), it moves to training or diagnosis and a
fresh set replaces it. The contributor path feeds this renewal.

#### 2.6 Prompt lists and coverage

- Lists are frozen and versioned, with a dev half and a test half.
- A coverage reference per domain fixes the proportions, for the lists as
  for the synthetic ink. No niche domain exceeds a few percent.
- Test prompts are used neither for training nor for the language model.

### 3. Experimental design

#### 3.1 The registered rule

Before any training, a rule file holds: the hypothesis, the primary
measure, the baseline, the arms, the seeds, the budget, the selection data,
the thresholds (minimum gain, non-regression margins), the stopping
condition and the test reading procedure.

#### 3.2 Control, single factor, seeds, equal budget

- A **control** arm identical in everything except the tested factor.
- **One factor per arm.** Two ideas, two arms, or two cycles.
- **At least 3 seeds** per arm. The decision rests on the mean over seeds;
  the best seed is chosen only afterwards, for release.
- **Same budget** (data, epochs, size) for every arm.

#### 3.3 Statistics

- **Difference between two models**: paired resampling of the same lines
  (or the same writers), 10,000 draws, 95 % interval. A gain is retained
  if the interval excludes zero **and** exceeds the rule's minimum gain.
- **Formulas exact or within k errors**: exact sign test on the formulas
  where the models differ.
- **Small categories**: thresholds in numbers of errors, written that way
  at registration.
- **Between-seed variance**: always reported; a difference smaller than
  this variance is not a result.
- **Several arms**: the order of comparison with the control is fixed in
  advance, or the threshold is corrected for the number of comparisons.

#### 3.4 Amendments

- Before any dev reading: free, dated.
- After: flagged in the rule and in the report, and the decision goes
  through a test never read.
- After the test reading: none. A new cycle is opened.

#### 3.5 Single test reading

The selected candidate and the baseline are read once, on the maintainer's
signal. Readings stay private; only aggregates leave.

### 4. Error diagnosis

Each dev error gets one main cause:

| Cause | Example |
| --- | --- |
| Symbol outside the vocabulary | ∀ before vocabulary v2 |
| Confused shape | 9 with a descending tail read as y; τ read as = |
| Segmentation | two strokes of one symbol split |
| Structure | superscript read inline, bound attached to the wrong symbol |
| Context | unlikely reading preferred ("+ =") |
| Capture | stray stroke, device wrongly described |

Automatic alignment (confusion matrix, label graph) classifies what it can.
The rest is classified by hand on a random sample of fixed size. The result
is a table "share of errors per cause": the heaviest cause gives the
hypothesis of the next cycle.

### 5. The loop

1. **Diagnosis** (section 4).
2. **Hypothesis**: one cause, one remedy, on the generator, model or
   decoding side.
3. **Registered rule** (section 3.1).
4. **Execution**: arms, seeds, control.
5. **Selection** on the dev set.
6. **Single test reading.**
7. **Report** in `eval/reports/`, aggregates only, negative results
   included.
8. **Release** if the criteria of section 6 are met.

For a change of the generator alone, steps 4 to 6 use G1, G1b, G2 and G3;
no model is released.

### 6. Release criteria

- Gain on the primary measure, confirmed on the test.
- No regression beyond the margin, per category, per domain and per device.
- Synthetic guard respected.
- Browser budget respected (size, time).
- Explicit agreement of the maintainer for any model trained on private
  ink.

### 7. Threats to validity

| Threat | Countermeasure |
| --- | --- |
| Single writer | Split by writer; "single writer" mention until then |
| Device differs between dev and test | Device strata (section 2.3) |
| Threshold finer than the measure | Thresholds in numbers of errors; cycle 0 |
| Worn dev set | Limited lifetime (section 2.5) |
| Prompts seen by the language model | Test prompts excluded (section 2.6) |
| Bias towards the maintainer's domains | Coverage reference (section 2.6) |
| Biased visual judgement | Blind review (G1b) |
| After-the-fact amendment | Rule of section 3.4 |

### 8. Ethics and data

- Adult contributors only; uses according to the ticked boxes; restricted
  or withdrawn captures excluded automatically.
- Private ink outside the repositories; reports in aggregates.
- Held-out captures do not leave the storage machine.
- Data and models compatible with commercial use.
- No label or training data produced by a large proprietary model.

### 9. First cycles

| Cycle | Object | Training |
| --- | --- | --- |
| 0 | Noise measurement: intervals on the existing captures, variance between the seeds already trained, target set sizes | none |
| 1 | Generator: 9 with a descending tail, slant, speed, judged by G2 and G3 | reduced model |
| 2 | M8.12 (vocabulary v2) under this protocol, syntactic validity filter as a decoding arm | full |
| 3 | First evaluation with several writers, when the contributor path provides enough | according to cycle 0 |

### 10. Maintainer decisions

Decided by the maintainer on 2026-12-20, with the rest of this ADR.

1. **Role of the maintainer's own ink**: training and diagnosis only as
   soon as other writers exist. Until then every result is labelled
   "single writer".
2. **Held-out writers**: 10 to 20 as a first order of magnitude, to be
   confirmed or refined by cycle 0.
   Cycle 0 recommendations, not decisions
   ([report](../../eval/reports/cycle0-noise-and-set-sizes.md)): keep
   10–20 writers, each writing at least 40 lines or 20 formulas per half,
   and choose within that range once the variation between writers is
   measured (one writer cannot measure it). About 10 writers detect a
   5-point CER difference; a 2-point difference needs about 16 if
   writers differ by up to 2 points, about 40 if they differ by 4. Line
   halves: at least 80 lines per category (400 per half), 40 per category
   as an interim step; letters and symbols with thresholds in numbers of
   errors. Formula halves: at least 200 formulas, with fixed-minus-broken
   thresholds and the sign test until then. Arm differences below
   1.5 CER points (twice the seed spread) are not results.
3. **Blind reviewers** (G1b): the maintainer alone to start with; other
   teachers join when available. This starting arrangement can be revised.
4. **Dev-set lifetime**: a dev set is retired after 5 selections.
5. **Public form**: this ADR and the pointer in
   [docs/evaluation.md](../evaluation.md#improvement-protocol).

## Consequences

- New rule files register the items of section 3.1 and use the statistics
  of section 3.3. Existing rule files are not edited; their runs finish
  under their own wording.
- Every report states the writer count and the devices, and carries the
  "single writer" mention while it applies.
- Small categories get thresholds in numbers of errors.
- The collection path must record the device and assign writers to groups
  at reception.
- Cycle 0 adds the statistical tooling and a report of the current noise
  and the set sizes to aim for; its numbers refine decision 2 as
  recommendations.
