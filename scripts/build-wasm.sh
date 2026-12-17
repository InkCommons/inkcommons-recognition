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
cp crates/wasm/js/{recognizer,persistence,collection}.{mjs,d.mts} "$out/"
{
    git rev-parse HEAD
    git status --short -- crates/{wasm,inkml,recognizer} Cargo.{toml,lock} scripts/build-wasm.sh
    rustc -Vv
    cargo -V
    echo "target=$target release lto=true strip=symbols RUSTFLAGS=${RUSTFLAGS:-} wasm-opt=$opt"
    sha256sum Cargo.{toml,lock} crates/{wasm,inkml,recognizer}/Cargo.toml crates/{wasm,inkml,recognizer}/src/*.rs \
        crates/recognizer/src/{ctc,ctc/writer,decode,offline,page}/*.rs scripts/build-wasm.sh "$raw"
    echo "raw_bytes=$(wc -c < "$raw")"
    cd "$out"
    sha256sum recognizer.wasm {recognizer,persistence,collection}.{mjs,d.mts}
    wc -c recognizer.{wasm,mjs} persistence.mjs collection.mjs
    echo "wasm_gzip_bytes=$(gzip -9nc recognizer.wasm | wc -c)"
} | tee "$out/build.txt"
