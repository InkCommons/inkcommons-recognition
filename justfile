# SPDX-FileCopyrightText: 2026 InkCommons contributors
# SPDX-License-Identifier: MIT

# Focused checks for the experimental graphometry crate.
set shell := ["bash", "-euo", "pipefail", "-c"]

graphometry-test:
    cargo test --locked -p inkcommons-graphometry

graphometry-wasm:
    cargo check --locked -p inkcommons-graphometry --lib --target wasm32-unknown-unknown

graphometry-lint:
    cargo clippy --locked -p inkcommons-graphometry --all-targets -- -D warnings

# Write a synthetic-only InkML integration sample to stdout.
graphometry-cycle seed="42":
    cargo run --locked -p inkcommons-graphometry --example synthetic_cycle -- {{quote(seed)}}

# Build and compare one synthetic case in native Rust and WebAssembly.
graphometry-wasm-parity:
    cargo build --locked -p inkcommons-wasm --example graphometry --target wasm32-unknown-unknown
    cargo build --locked -p inkcommons-graphometry --example measure
    node crates/graphometry/js/wasm-parity.mjs target/wasm32-unknown-unknown/debug/examples/graphometry.wasm target/debug/examples/measure

# Requires the TypeScript compiler on PATH; no runtime dependency is added.
graphometry-types:
    tsc --project crates/graphometry/js/tsconfig.types.json
