# 0050 · Browser module size and edit latency budgets

- Status: accepted (2026-12-25, maintainer decision)
- Date: 2026-12-25
- Task: [M5.2 follow-up · #325](https://github.com/InkCommons/inkcommons-recognition/issues/325)

## Context

[ADR 0013](0013-page-analysis.md) keeps page analysis out of the default
line package pending a size review. An editor that groups a page needs
analysis, the [page reader](../architecture.md#page-analysis) and the line
recogniser in one browser module. The [M3.3 report](../../eval/reports/m3.3-wasm-budget.md)
proposed 512 KiB raw and 200 KiB gzip for the line module, and 100 ms p95
for a one-word greedy reading. Editors need budgets for that module and
for the time from an edit to the changed line's preview and final
reading, so the JS package exposes a page API only when both fit. The
[replay measurements](../../eval/reports/m5.2-page-edit-latency.md) give
the edit costs.

This ADR first proposed a page share of at most 128 KiB raw and 48 KiB
gzip, and a page module of at most 640 KiB raw and 248 KiB gzip. The
line module alone was then 889,903 bytes and the page module 1,211,315.
The [size report](../../eval/reports/m5.2-browser-module-size.md) traces
the growth since M3.3 to line features the package uses, and reduces the
module without changing replies. After that reduction the maintainer
accepted an engine of up to 1 MB.

## Decision

- **Size:** the browser module the product loads, `recognizer.wasm` with
  line reading, test-time augmentation for final readings, page analysis
  and page editing, is at most **1,000,000 bytes** as built by
  `scripts/build-wasm.sh`. Its gzip size is recorded in `build.txt` for
  information, without a budget. The separate share, page module and
  M3.3 line budgets are dropped: the product loads one module, so one
  budget covers what it downloads.
- **Build:** a `wasm` Cargo profile (opt-level `s`, LTO, abort on panic,
  stripped) with the `page` feature, then `wasm-opt -Oz` from the pinned
  Binaryen version 133 (Apache-2.0, a build tool whose code is not linked
  into the module). Native release builds keep opt-level 3. Revisit the
  opt-level only with the [replay](../../eval/reports/m5.2-page-edit-latency.md)
  measured on the same host.
- **Gate:** `scripts/build-wasm.sh` fails above the size budget, so CI
  fails through `check.sh`.
- **Edit latency**, in a browser worker on the M3.3 laptop proxy, from
  the request to the parsed reply, with a model of the released line
  model's size, on lines of up to eight words:
  - changed-line preview at most **50 ms p50 and 100 ms p95**, the M3.3
    greedy budget for one to three words;
  - edit to final reading of the changed lines (preview then final) at
    most **200 ms p50 and 400 ms p95**, the M3.3 beam budget for eight
    words;
  - grouping alone at most **16 ms p95**, one display frame.
- The JS package exposes page analysis and page editing (`analyzePage`,
  `openPage`) because the module meets both the size and the latency
  budgets.

## Measurements

Same source, Rust 1.100.1, synthetic replay of the M5.2 pages with a
seeded model of the released shape; details in the
[size report](../../eval/reports/m5.2-browser-module-size.md).

| Module | Bytes | gzip -9 bytes |
| --- | ---: | ---: |
| Line module before (release, LTO, no `wasm-opt`) | 887,677 | 342,126 |
| Page module before | 1,212,336 | 436,948 |
| `recognizer.wasm` with page analysis and editing, after | 768,055 | 335,362 |
| Line module alone, after (information) | 576,056 | 264,581 |

Test-time augmentation was not yet merged. Its author measured 16,740
bytes more for it at opt-level 3 without `wasm-opt`, which leaves about
215,000 bytes of room; the CI gate checks the merged module.

Edit to final, Node, best of the interleaved rounds on a shared host:
102.5 / 185.8 ms p50 / p95 before, 106.0 / 178.8 ms after; previews
20.5 / 32.1 and 23.0 / 33.9 ms. In Chromium 153: 108.6 / 223.0 ms before, 114.1 / 213.4 ms after; previews 20.9 / 40.7 and 23.0 / 41.1 ms. Both fit the latency
budgets. Grouping alone measured 2.4 ms p95 in Chromium in the
[analysis report](../../eval/reports/m5.2-page-analysis.md).

## Consequences

- The JS package gets a page API. Hosts must discard replies superseded
  in transit, as ADR 0013 says. The page reader also rejects revisions
  older than its last final one, and reads without language resources.
- Any feature that pushes `recognizer.wasm` above 1,000,000 bytes fails
  CI. Options recorded in the size report, each needing a decision:
  NFC on the host (about 125,000 bytes, an ABI change), opt-level `z`
  (about 80,000 bytes, 9 to 18 % slower readings), a text-only page module
  (about 5 %).
- The measurements use a seeded untrained model of the right shape.
  Retest with the released model and sidecars, on physical laptops and
  phones, before treating the latency budgets as release gates.
