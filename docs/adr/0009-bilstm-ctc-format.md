# 0009 · BiLSTM-CTC model exchange v1

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17
- Tasks: [M3.1 and M3.2 · #26](https://github.com/InkCommons/inkcommons-recognition/issues/26)

## Context

[ADR 0005](0005-inference-runtime.md) chose a hand-written forward pass.
Before training, we need to detect differences in gate order, memory layout,
state handling, preprocessing and alphabet order across Julia and Rust.

## Decision

Adopt [bilstm-ctc-v1](../spec/model-format.md). Keep Flux's logical arrays
and IFCO order. Julia writes a small F32-only safetensors profile directly.
Rust reads the header with the alloc-only safetensors crate, validates the
whole layout and packs each matrix once. The recognizer owns the packed
weights and resets both directions per line.

Bind the [feature configuration](0007-line-features-v1.md) and SHA-256 of
the ordered [decoder alphabet](0008-ctc-decoding.md) to the weights in the
header. The host supplies both byte slices. The reference recognizer uses
the existing default beam search. Keep the result and InkML contracts unchanged.

Generate a seeded, untrained export during CI on both Julia versions. Compare
every logit and log probability with an absolute tolerance of 1e-5. This
exercises Flux's fast activations against Rust's scalar math without storing
weights in Git.

## Consequences

The loader needs no graph interpreter, file access or platform inference
library. Format changes require a new identifier. The alphabet digest detects
accidental mismatches but provides no authenticity guarantee. The fixture
uses only synthetic points and random parameters, with no external data,
licence or consent requirements. Repeat parity with the trained checkpoint
and measure device budgets separately in M3.3.
