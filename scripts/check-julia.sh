#!/usr/bin/env bash
# Run both sides of the parity check against the same freshly exported weights.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked -p inkcommons-preprocess-ffi -p inkcommons-eval --release --target-dir target
export INKCOMMONS_REQUIRE_PREPROCESS=1
export INKCOMMONS_PARITY_DIR="$PWD/target/parity"
julia --project=ml -e 'using Pkg; Pkg.resolve(); Pkg.test()'
cargo test --locked -p inkcommons-recognizer --test parity -- --ignored --nocapture
