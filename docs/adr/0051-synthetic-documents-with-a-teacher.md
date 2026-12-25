# 0051 · Synthetic documents with an oracle generator and a teacher filter

- Status: accepted (2026-12-25, maintainer decision)
- Date: 2026-12-25
- Task: [#388](https://github.com/InkCommons/inkcommons-recognition/issues/388)
- Pilot: [teacher pilot report](../../eval/reports/teacher-pilot.md)

## Context

No real page corpus can be used. The 2026-12-25 shortlist in
[#326](https://github.com/InkCommons/inkcommons-recognition/issues/326)
found no public set of mixed online pages that also allows commercial use
([data policy](../data-policy.md), rule 4). The maintainer approved none, so
real-page evaluation stays blocked. The maintainer's direction (2026-12-25):
"il faut qu'on utilise un professeur ou oracle pour progresser, en générant
des documents synthétiques".

The project already has three pieces:

- **The InkCommons Cursive engine and its generators** know the exact truth
  of what they write: characters, words, lines, mark hosts and LaTeX.
  `inksynth pages`
  ([#321](https://github.com/InkCommons/inkcommons-recognition/issues/321),
  [#384](https://github.com/InkCommons/inkcommons-recognition/pull/384))
  writes seeded pages with saved truth (`PageTruth` v1) and a fixed test
  split. `graphometry::layout::write_page`
  ([#372](https://github.com/InkCommons/inkcommons-recognition/pull/372))
  lays lines out from a population profile. `inksynth images` renders lines
  and single-column pages to RGB images.
- **The M2.12 style sampler** draws writers from a population of at least 5
  writers ([style sampler](../data/style-sampler.md)).
- **A coherence check with read-back.** The M2.12 pools reject a sample
  when the M2.9 preview reads it with a CER above 0.5 (`[coherence]`,
  `max_read_cer`).

That read-back is circular. It keeps what our own model already reads and
drops styles it reads badly, even when those styles are legible. It cannot
tell an illegible sample from one our model has not learned yet.

## Decision

The maintainer accepted this ADR on 2026-12-25 with these binding rules:

- **Two failures to drop.** A synthetic line is dropped only when both the
  teacher and the internal reader fail on it.
- **No test split.** The filter never reads a test split.
- **Bias guard.** Flag rates are reported by style group.
- **Separate go for real ink.** Real-ink pseudo-labels, kept where the
  teacher and our model agree, need a separate maintainer go.
- **No Python.** Teacher clients and filter tools are Julia or Rust
  (AGENTS.md rule 7).

Progress on documents comes from synthetic documents. Their truth is exact.
An independent teacher reads them before any training use. The work has
three roles, run in that order.

### 1. The generator is the oracle

Documents are an extension of `inksynth pages`, not a second generator. The
constraints of the #384 format hold:

- `PageTruth` uses `deny_unknown_fields`. New truth needs optional
  `#[serde(default)]` fields or a `TRUTH_VERSION` bump.
- Line words, drawing groups and maths groups partition the stroke
  ordinals. `classes` and `written` have one entry per stroke.
- A mark host is the first stroke of its letter, in the same word.
- The v1 test split (seed 321, 240 pages, hash `20990d59…2d4c`) is never
  changed silently. Any generator change bumps the generator `VERSION` and
  builds a new test split. Test hands and templates stay disjoint from
  development.

Planned content, as new templates under a documents generator version
(v2):

- paragraphs and headings;
- lists with bullets or numbers;
- inline and displayed formulas (the `inksynth-math-1` templates and the
  cursive maths generator);
- systems of equations with a brace;
- tables with ruled or implied cells;
- diagrams and arrows;
- underlines, crossings-out and margin notes.

Truth v2 adds regions (paragraph, heading, list item, table cell, margin
note, display formula), reading order, and the class of every stroke. New
classes (bullet, table rule, brace, arrow, underline, crossing-out) need the
version bump and a wider confusion matrix. Each one gets its own group kind,
so the strokes are still partitioned. A crossing-out records the words it
strikes. Words, lines, LaTeX and mark hosts keep the v1 meaning.

Realism controls, and where each one lives:

| Control | Source |
|---|---|
| Ruling | page ruling hint (v1) and `inksynth images --ruling` |
| Slant drift, size drift, line wander | writer prior (`[style.prior]`), layout `size_drift/*`, `line/baseline_bow`, `line/word_offset_sd`, `line/margin_drift` |
| Pen pressure | `[writer].pressure` |
| Sampling rate | `[augmentation].rate_hz` |
| Writers | population profiles only, at least 5 writers, `privacy.publishable = true`. Never an individual profile |

Each document renders to an image with the `inksynth images` rasteriser,
for the teacher. The ink and the truth stay as the training input.

### 2. A teacher checks legibility and realism

A teacher is a strong reader that does not depend on our models. It reads
the rendered image of every synthetic document, without the truth. The
filter compares that reading with the known truth.

- **Teachers.** Only models approved in `data/models.toml` (role
  `teacher`, commercial use and training on outputs allowed) run. Image
  readers on rendered ink are preferred, because they share no ink features
  with our online models. The pilot chose the default teacher (see the
  report). Our own strongest offline combination (M2.12 with TTA, and the
  M8.16 maths model) is an *internal* teacher. It gives a second signal but
  never the filter decision alone, for the reason in Context.
- **The teacher does not label.** In this role the generator's truth stays
  the label. The teacher only decides whether a document is kept, flagged
  or dropped.
- **Rule.** The filter reads lines, using the generator's line boxes, and
  compares folded text (case, accents and punctuation removed) with the
  truth. The pilot found a lenient teacher: its language prior reads
  degraded ink, and it sometimes writes fluent text that is not on the
  page. So the rule uses two signals:
  - a line is *flagged* when the teacher's folded CER is above a
    threshold, or when its reading is more than twice the truth length (a
    runaway);
  - it is *dropped* only when the internal teacher also fails;
  - a line that only our model fails is kept, because it is a training
    signal;
  - a line that only the teacher fails goes to the visual audit.

  The thresholds are frozen from a development sample before any training
  use. The pilot suggests 0.2.
- **Bias guard.** The filter must not quietly remove legible but unusual
  styles. The report gives the flag rate by hand, population group,
  language and template. A group whose flag rate is more than twice the
  overall rate goes to a visual audit before its documents are dropped. A
  person looks at flagged documents and at a random sample of kept ones.
- **Splits.** The filter never reads or tunes on the fixed test split. When
  a new test split is built, the frozen filter rule applies to it the same
  way as to development, with no tuning on its results.
- **Maths.** A general reader may not be strong on handwritten maths. Maths
  documents are filtered on their text parts, and their formulas through
  the internal maths teacher, until an approved teacher is measured on
  synthetic maths.

### 3. A pre-registered training campaign

Filtered synthetic documents enter training only under the improvement
protocol ([ADR 0041](0041-improvement-protocol.md)):

- rule frozen before training;
- a control arm on unfiltered documents and a filtered arm, with the same
  seeds and size;
- selection on synthetic development pages and the existing approved real
  development sets;
- the real test sets read once.

### 4. Later and gated: a teacher on unlabeled real ink

This part is design only. It is not run under this ADR.

- **Pseudo-labels.** On real ink with no truth, keep a teacher reading only
  where the teacher and our model agree. Use those readings for
  self-training or distillation.
- **Disagreement rate.** The disagreement between the teacher and our model
  estimates the real-page error without hand labels. The pilot measures how
  well agreement predicts correctness on synthetic ink, which calibrates
  this estimate.
- **Private and contributor ink.**
  - The maintainer's own captures may train models outside the repository,
    but only locally on the maintainer's storage machine. They never go to
    a repository, the Hub or the remote training host.
  - Contributor ink is used only as its notice and routing allow
    ([ADR 0025](0025-contributor-credit-and-uses.md), data policy rule 7).
  - Any such use needs a separate, dated maintainer decision.
- **Held-out sets.** Real held-out dev and test sets are never pseudo-labelled
  and never leave the maintainer's machine.

## Consequences

- Document work has a source of exact truth, and a check that does not
  come from the model being trained.
- Teacher runs are offline and never ship. Every teacher needs an approved
  register entry first.
  - Qwen3-VL-4B-Instruct is the primary teacher, with a pinned GGUF
    snapshot.
  - PaddleOCR-VL was approved on 2026-12-25.
  - PP-OCRv5 recognition, PP-DocLayout_plus-L and GOT-OCR-2.0 stay
    candidates. Their licence is not clear for the weights (see
    `data/models.toml`).
  - TrOCR handwritten is rejected.
- A teacher's blind spots become blind spots of the filter. The bias guard
  and the internal second signal limit this, but they do not remove it.
- Synthetic results stay labelled as synthetic. They are not real-page
  results, so #326 stays blocked.

## Amendment 1 (2026-12-25, maintainer decision): teacher reads only where it can matter

Accepted by the maintainer on 2026-12-25 (#388 phase 2).

A line is dropped only when both readers fail. A line the internal reader
reads is therefore kept, whatever the teacher says. Reading such a line
with the teacher changes no decision. It only measures the teacher.

- **Reads.** The teacher reads:
  - every line the internal reader fails;
  - a seeded audit sample of the other lines.

  A line belongs to the sample when the first 8 bytes of
  SHA-256("teacher-audit/<seed>/<document>/<line>") are below the audit
  fraction. The sample depends only on the seed and the line, so it stays
  the same when a split grows. The filtered manifest records the fraction
  and the seed. A fraction of 1 reads every line, as before.
- **Same decisions.** The kept and dropped lines are exactly those of a
  full read. On documents-v1 valid, a full read and a 10 % audit gave
  identical decisions.
- **Bias guard.**
  - Drop rates and internal-reader failure rates stay exact.
  - Teacher failure rates (the flag rates) are exact on the lines the
    internal reader fails. On the other lines, they are estimated from the
    audit sample, which weights each failure by 1 / fraction.
  - Tables give the audit size of every group.
  - A group whose estimated flag rate is more than twice the overall rate
    still goes to the visual audit.
  - So do the sampled lines that only the teacher fails.
- **Default.** Train uses a 10 % audit. A small split, such as valid, may
  be read in full.

## Amendment 2 (2026-12-25, maintainer decision): no unfiltered control in M2.13

For M2.13 ([rule](../../eval/thresholds/m2.13-lines.toml), amendment 1),
the unfiltered control arm of section 3 is declared non-informative: on
documents-v1 train the filter drops 47 of 21,197 lines (0.2 %), so the
filtered and unfiltered pools are nearly the same. The useful contrast is
the current mix against the filtered document lines (C against D). The
other conditions of section 3 hold. A later campaign whose filter drops a
material share of lines keeps the unfiltered control.
