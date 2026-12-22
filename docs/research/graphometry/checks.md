<!--
SPDX-FileCopyrightText: 2026 InkCommons contributors
SPDX-License-Identifier: MIT
-->

# First-slice verification

2026-12-22, isolated Recognition worktree based on `826c3ff`, Rust 1.98.1,
offline Cargo dependencies. No human ink, model weights, training or transfer.

- `cargo test --offline --locked -p inkcommons-graphometry -j 1`: fourteen
  integration tests pass. Seven cover geometry and channel validity; three
  cover time units, independent trace clocks and invalid timestamps; four
  cover seeded synthesis, provenance, rejection and input preservation.
- `cargo clippy --offline --locked -p inkcommons-graphometry --all-targets -j 1
  -- -D warnings`: passes.
- `cargo check --offline --locked -p inkcommons-graphometry --lib --target
  wasm32-unknown-unknown -j 1` and the separate `inkcommons-wasm` graphometry
  example build pass. The Node parity test compared full native and Wasm JSON
  for a synthetic trace with absent and caller-attested time units, plus
  malformed input, unsupported units, oversized input and error redaction.
  The same test also passed with debug custom sections removed using
  `wasm-tools strip`.
- A Chromium offline smoke test was started but stopped by the memory guard;
  it has not passed and must be repeated when resources permit.
- `RUSTDOCFLAGS='-D warnings' cargo doc --offline --locked --no-deps -p
  inkcommons-graphometry -j 1`: passes.
- The timing example produced schema-valid reports both with no time assertion
  and with caller-assumed milliseconds. The former reports no mean speed; the
  latter estimates speeds for four synthetic traces in `source_unit/s`.
- The `synthetic_cycle` example produced identical InkML in two runs at seed 42.
  The generated document retained explicit synthetic provenance and the pinned
  Cursive revision; `measure` re-read its four traces and its JSON passed schema
  validation. Both fitted examples are synthetic and related.
- The `measure` example processed the existing synthetic `ecole-bonjour.inkml`
  fixture (four traces). Its JSON validated against the new draft-2020-12
  schema using Ajv 2020; a non-null value for an unavailable metric was rejected.
- The compile-only TypeScript client passes `just graphometry-types` in strict
  NodeNext mode with TypeScript 6.0.3 already installed in the local Core
  checkout. It checks nullable status narrowing, supported time units, required
  identifiers and the synchronous measurement return.
- `rustfmt --check` and `git diff --check` pass. The REUSE executable was not
  available; new files carry MIT SPDX metadata but repository-wide REUSE
  compliance was not verified. Full workspace CI was not run.

These checks do not establish numerical robustness for all valid InkML,
scientific fidelity, dataset representativeness, or recognition improvements.

A proposed Chromium run on GEEKR9 was not started: the VASS memory guard
stopped the transfer before any file arrived. The empty uniquely named remote
scratch directory was removed. No remote unit or reservation was created.

After adding the separate Wasm example, a targeted Wasm Clippy pass was also
started and stopped by the VASS memory guard before completion. The core
crate's targeted Clippy pass had succeeded; this does not establish that the
new Wasm example is warning-free. No code was changed after the guard stopped.

## Follow-up: turning angles and source indexing

After the changes above, `cargo test --offline --locked -p inkcommons-inkml
-p inkcommons-graphometry --features inkcommons-inkml/profile -j 1` passed:
20 graphometry tests, including five analytical turning-angle cases and the
indexed measurement test, and 21 InkML integration tests plus one doc test.
The standalone graphometry Wasm example and native CLI were rebuilt, and the
Node parity test passed using the stripped current Wasm.
The strict TypeScript client check also passed with the updated angle units.

The Rust API retains the original XML and element and attribute byte ranges;
it does not resolve channel contexts or clocks. The JSON report and current
JavaScript adapter do not expose this source index. Older checks above are
historical results and have not all been repeated on this revision. In
particular, the Chromium smoke test and targeted Wasm Clippy remain outstanding.
A fresh combined InkML and graphometry Clippy attempt was also stopped by the
memory guard before producing a result.
