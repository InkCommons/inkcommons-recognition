# 0005 · Small Rust inference runtime for the first CTC model

- Status: proposed
- Date: 2026-12-17
- Task: [M0.7 · #11](https://github.com/InkCommons/inkcommons-recognition/issues/11)

## Context

[ADR 0002](0002-online-recognition-rust-wasm.md) puts inference in Rust on
native and `wasm32-unknown-unknown`. The host supplies safetensors bytes.
The default recognizer must work locally without C/C++ dependencies, worker
threads, file access or network access. M2.2 will determine the encoder.

## Decision

Start with a hand-written forward pass for a small, fixed baseline. Implement
only the operations used by the exported model behind `Recognizer`. Keep
loading, preprocessing and CTC decoding independent of the tensor kernels.
Use the Rust safetensors reader, check names, dtypes, dimensions and allocation
bounds, and return errors for invalid inputs. Keep the benchmark's synthetic
weights, host code and panic-based assertions out of the recognizer.

The [M0.7 measurements](../research/rust-runtime-survey.md#results) favour
this choice for download size and Wasm memory. Burn Flex reduced warm
latency from 0.435 to 0.311 ms per 500 points in Node, while the Wasm
module grew from 167,100 to 546,999 bytes. Burn Flex is the first
alternative to evaluate if the encoder needs many new kernels. Its Rayon
feature is optional. Candle's CPU path depends on Rayon and needs an audit
for implicit thread and system access. tract brings a graph optimizer, a
larger module and a build that can include C on other native targets.

## Consequences

We own kernel correctness, scratch-space use and optimization. The toy
convolution measures neither long-range sequence modelling nor recognition
quality. Before adopting the runtime for the released checkpoint, repeat the
comparison with the actual M2.2 shapes, including recurrent state or attention
where applicable. M3.1 must check Julia and Rust logits within a documented
tolerance and compare decoded sequences on fixed inputs. M3.3 must measure
cold start, warm latency and peak memory in browsers on a laptop and phone.

Revisit this proposal if the real model misses those device budgets or
maintaining its operators becomes disproportionate. Any replacement must
pass the same parity tests and build without threads or external I/O on
both targets. This proposal changes no shared contract.
