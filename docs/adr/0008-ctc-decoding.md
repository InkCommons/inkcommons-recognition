# 0008 · CTC decoding and candidate confidence

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17
- Task: [M2.3 · #21](https://github.com/InkCommons/inkcommons-recognition/issues/21)

## Context

The encoder and decoder must agree on column order and frame alignment.
Several CTC paths can spell the same text. Editors need one alignment per
reading and a bounded score for ranking alternatives in a
[v1 snapshot](../spec/recognition-result.md).

## Decision

Package the ordered alphabet with the weights. Supply one source index per
encoder frame from the [line feature map](0007-line-features-v1.md). Record
the alphabet, optional lexicon and character model, search settings and
scoring parameters with each model revision. The
[architecture guide](../architecture.md#ctc-decoding) defines the byte
formats and scoring rules.

Use greedy decoding as the width-one baseline when language scoring and
constraints are off. Ordinary prefix pruning at width one can select a
different text because it merges path probabilities. For wider beams,
follow the [survey proposal](../research/online-hwr-survey.md#decoding-and-confidence).
Recompute the full CTC probability for each surviving text before selecting
the top N. Use Viterbi for the representative alignment and softmax over
returned texts for confidence.

## Consequences

The forward pass recovers paths lost during pruning for surviving texts
only. A single candidate always scores 1, even on ambiguous ink. Changing
N can change every confidence. Tune search weights on validation writers
and evaluate calibration separately before reporting the probability of
a correct line. No result or InkML schema changes are required.
