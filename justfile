set positional-arguments

default:
    @just --list

# Install dependencies, build Rust tools and cache the verified public starting model.
train-setup:
    cargo build --locked --release --target-dir target -p inkcommons-synth -p inkcommons-eval -p inkcommons-preprocess-ffi
    julia --startup-file=no --project=ml -e 'using Pkg; Pkg.instantiate()'
    julia --startup-file=no --project=ml ml/scripts/campaign.jl setup

# Fine-tune independently on synthetic ink. Example: just train 42 3
train seed="random" runs="1" profile="standard":
    @julia --startup-file=no --threads=1 --project=ml ml/scripts/campaign.jl train "$1" "$2" "$3"

# Focused checks for the experimental graphometry crate.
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
