#!/usr/bin/env bash
# Build the runtime files and record their provenance and sizes.
set -euo pipefail
out=${1:?usage: scripts/build-wasm.sh OUTPUT_DIRECTORY}
mkdir -p "$out"
out=$(cd "$out" && pwd)
cd "$(dirname "$0")/.."
target=wasm32-unknown-unknown
export CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_STRIP=symbols
cargo build --locked --release --target-dir target --target "$target" -p inkcommons-wasm
raw="target/$target/release/inkcommons_wasm.wasm"
wasm="$out/recognizer.wasm"
opt=unavailable
if command -v wasm-opt >/dev/null; then
    opt="$(wasm-opt --version) -O3 --all-features"
    wasm-opt -O3 --all-features "$raw" -o "$wasm"
else
    cp "$raw" "$wasm"
fi
cargo build --locked --release --target-dir target --target "$target" -p inkcommons-wasm --example school_replay
replay="target/$target/release/examples/school_replay.wasm"
cp "$replay" "$out/school-replay.wasm"
cargo build --locked --release --target-dir target --target "$target" -p inkcommons-wasm --example math
math="target/$target/release/examples/math.wasm"
if command -v wasm-opt >/dev/null; then
    wasm-opt -O3 --all-features "$math" -o "$out/math.wasm"
else
    cp "$math" "$out/math.wasm"
fi
cp crates/wasm/js/{recognizer,persistence,collection,school-replay,math}.{mjs,d.mts} "$out/"
{
    git rev-parse HEAD
    git status --short -- crates/{wasm,inkml,recognizer,gesture} Cargo.{toml,lock} scripts/build-wasm.sh
    rustc -Vv
    cargo -V
    echo "target=$target release lto=true strip=symbols RUSTFLAGS=${RUSTFLAGS:-} wasm-opt=$opt"
    sha256sum Cargo.{toml,lock} crates/{wasm,inkml,recognizer,gesture}/Cargo.toml crates/{wasm,inkml,recognizer,gesture}/src/*.rs \
        crates/recognizer/src/{ctc,ctc/writer,decode,offline,page}/*.rs crates/wasm/examples/{school_replay,math}.rs scripts/build-wasm.sh "$raw" "$replay" "$math"
    echo "raw_bytes=$(wc -c < "$raw")"
    cd "$out"
    sha256sum recognizer.wasm school-replay.wasm math.wasm {recognizer,persistence,collection,school-replay,math}.{mjs,d.mts}
    wc -c recognizer.{wasm,mjs} persistence.mjs collection.mjs school-replay.{wasm,mjs} math.{wasm,mjs}
    echo "wasm_gzip_bytes=$(gzip -9nc recognizer.wasm | wc -c)"
    echo "math_wasm_gzip_bytes=$(gzip -9nc math.wasm | wc -c)"
} | tee "$out/build.txt"
