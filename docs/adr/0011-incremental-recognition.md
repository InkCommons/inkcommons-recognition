# 0011 · Incremental recognition of one open line

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17
- Task: [M3.4 · #38](https://github.com/InkCommons/inkcommons-recognition/issues/38)

## Context

An editor needs a reading after pen-up and the same final alternatives,
scores and alignments as batch recognition. The [v1 result](../spec/recognition-result.md)
allows a new snapshot to revise every character. A late accent can change
the [normalisation](0007-line-features-v1.md) of every stroke. Even at
constant scale the backward LSTM sees the new suffix, and the next layer
uses both directions. A pen lift or a large horizontal gap gives no safe
boundary for reusing those states.

## Decision

Use one editor-selected line per request, matching the [batch model](0009-bilstm-ctc-format.md).
Keep the line open until the host commits it. Leave page segmentation to
M5.2. Splitting at guessed word gaps would lose cross-word context and
require a rule for stitching spaces, scores and spans.

Append strokes without running inference. On demand, recompute the current
line and return a greedy width-one preview marked partial. Keep only the
latest log probabilities and source index map alongside the session ink.
An append, successful removal or undo invalidates both immediately, even
for an empty stroke. Reuse them for unchanged previews and run the same
width-16 beam as batch on finish. With no current preview, call batch
directly. Finishing consumes the request.

## Consequences

- A preview has at most one candidate. Its score of 1 says nothing about
  stability. The final beam can change the best text and every alignment.
- For T frames and C classes the cache holds T × C floats and T pairs of
  source indices. Preview cost grows with the open line. With comparable
  frames added per stroke, previewing every stroke takes quadratic total
  encoder work. The host can [coalesce edits](../architecture.md#incremental-recognition).
- [Native measurements](../../eval/reports/m3.4-incremental.md) separate
  preview from final search. Revisit bounded-context previews if browser
  or phone measurements miss the interaction budget. Final equality
  still requires the complete line.
- The batch API, model files, result and InkML contracts stay unchanged.
