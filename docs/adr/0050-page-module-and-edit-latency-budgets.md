# 0050 · Page module size and edit latency budgets

- Status: proposed
- Date: 2026-12-25
- Task: [M5.2 follow-up · #325](https://github.com/InkCommons/inkcommons-recognition/issues/325)

## Context

[ADR 0013](0013-page-analysis.md) keeps page analysis out of the default
line package pending a size review. An editor that groups a page needs
analysis, the [page reader](../architecture.md#page-analysis) and the line
recogniser in one browser module. The [M3.3 report](../../eval/reports/m3.3-wasm-budget.md)
proposed 512 KiB raw and 200 KiB gzip for the line module, and 100 ms p95
for a one-word greedy reading. Editors now need budgets for the page
module and for the time from an edit to the changed line's preview and
final reading, so the JS package exposes a page API only when both fit.
The [replay measurements](../../eval/reports/m5.2-page-edit-latency.md)
give the current costs.

## Decision

Measure the page module as the line module built with page analysis and
the page reader, LTO, stripped symbols and no `wasm-opt`, at the same
commit as the line module. Count the page share as the difference.

- **Size:** the page share is at most **128 KiB raw and 48 KiB gzip**, and
  the whole page module at most **640 KiB raw and 248 KiB gzip**, the line
  budget plus that share. A page editor then downloads at most a quarter
  more than a line editor.
- **Edit latency**, in a browser worker on the M3.3 laptop proxy, from
  the request to the parsed reply, with a model of the released line
  model's size, on lines of up to eight words:
  - changed-line preview at most **50 ms p50 and 100 ms p95**, the M3.3
    greedy budget for one to three words;
  - edit to final reading of the changed lines (preview then final) at
    most **200 ms p50 and 400 ms p95**, the M3.3 beam budget for eight
    words;
  - grouping alone at most **16 ms p95**, one display frame.
- Expose a page API in the JS package only when the page module meets
  both the size and the latency budgets. Until then the page reader stays
  in the optional probe.

## Consequences

- Latency fits with room on the synthetic pages; size does not. The
  page share is about two and a half times the proposed share raw and
  twice it gzip, and the line module alone is above 640 KiB, so the JS
  package gets no page API yet. Reducing it needs analysis code that a
  text page editor can leave out, such as formula region detectors, or
  a separate decision to raise the budget.
- The line module itself already exceeds its M3.3 budget. This ADR does
  not change that budget. It makes the page share measurable on its own.
- The measurements use a seeded untrained model of the right shape.
  Retest with the released model and sidecars, on physical laptops and
  phones, before turning the budgets into release gates.
- Hosts must discard replies superseded in transit, as ADR 0013 says.
  The page reader also rejects revisions older than its last final one.
