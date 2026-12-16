# Evaluation

Draft. Task M0.6 turns this into the agreed protocol.

## Metrics

- **CER:** character edit distance divided by reference length, over Unicode scalar values after normalisation.
- **WER:** word edit distance over whitespace-separated tokens after normalisation.
- Rates are micro-averaged: total errors over total reference length for a corpus.

Implemented in `crates/eval/src/metrics.rs` and exposed as `inkrec score refs.tsv hyps.tsv`.

## Normalisation (current)

Applied to reference and hypothesis before scoring:

- Unicode NFC.
- Typographic apostrophes and quotes become ASCII (`’` → `'`, `«»“”` → `"`).
- No-break spaces become spaces; runs of whitespace collapse; leading and trailing whitespace is removed.
- Case and accents are **kept**: `été` and `ete` differ. Accents matter in French.

Open questions for M0.6: punctuation-insensitive variants, ligatures (`œ`), reporting both strict and lenient rates.

## Test sets

Each language gets a fixed test set that is never used for training or model selection. Splits are by writer, not by sample, so a writer never appears in both train and test. Synthetic test sets are reported separately from real ones.

## Reports

One Markdown file per experiment in `eval/reports/`, with model, data versions, seed, CER and WER per corpus, latency if measured, and the exact commands.
