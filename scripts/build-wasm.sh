#!/usr/bin/env bash
# Build the runtime files and record their provenance and sizes.
set -euo pipefail
out=${1:?usage: scripts/build-wasm.sh OUTPUT_DIRECTORY}
mkdir -p "$out"
out=$(cd "$out" && pwd)
cd "$(dirname "$0")/.."
target=wasm32-unknown-unknown
# ADR 0050: the browser module holds line reading and page analysis and
# editing, at most 1,000,000 bytes after wasm-opt.
max_bytes=1000000
cargo build --locked --profile wasm --target-dir target --target "$target" -p inkcommons-wasm --features page
raw="target/$target/wasm/inkcommons_wasm.wasm"
wasm="$out/recognizer.wasm"
# Stripping drops the target_features section: name rustc's default
# wasm32 features so that wasm-opt keeps them and adds no others.
features=(--enable-bulk-memory --enable-bulk-memory-opt --enable-call-indirect-overlong
    --enable-multivalue --enable-mutable-globals --enable-nontrapping-float-to-int
    --enable-reference-types --enable-sign-ext)
opt="$(scripts/wasm-opt.sh --version) -Oz ${features[*]}"
scripts/wasm-opt.sh -Oz "${features[@]}" "$raw" -o "$wasm"
export CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_STRIP=symbols
cargo build --locked --release --target-dir target --target "$target" -p inkcommons-wasm --example school_replay
replay="target/$target/release/examples/school_replay.wasm"
cp "$replay" "$out/school-replay.wasm"
cargo build --locked --release --target-dir target --target "$target" -p inkcommons-wasm --example math
math="target/$target/release/examples/math.wasm"
if command -v wasm-opt >/dev/null; then
    math_opt="$(wasm-opt --version) -O3 --all-features"
    wasm-opt -O3 --all-features "$math" -o "$out/math.wasm"
else
    math_opt=unavailable
    cp "$math" "$out/math.wasm"
fi
cp crates/wasm/js/{recognizer,persistence,collection,school-replay,math}.{mjs,d.mts} "$out/"
{
    git rev-parse HEAD
    git status --short -- crates/{wasm,inkml,recognizer,gesture} Cargo.{toml,lock} scripts/{build-wasm,wasm-opt}.sh
    rustc -Vv
    cargo -V
    echo "recognizer: target=$target profile=wasm features=page RUSTFLAGS=${RUSTFLAGS:-} wasm-opt=$opt"
    echo "math, school replay: target=$target release lto=true strip=symbols; math wasm-opt=$math_opt"
    sha256sum Cargo.{toml,lock} crates/{wasm,inkml,recognizer,gesture}/Cargo.toml crates/{wasm,inkml,recognizer,gesture}/src/*.rs \
        crates/recognizer/src/{ctc,ctc/writer,decode,offline,page}/*.rs crates/wasm/examples/{school_replay,math}.rs scripts/{build-wasm,wasm-opt}.sh "$raw" "$replay" "$math"
    echo "raw_bytes=$(wc -c < "$raw")"
    cd "$out"
    sha256sum recognizer.wasm school-replay.wasm math.wasm {recognizer,persistence,collection,school-replay,math}.{mjs,d.mts}
    wc -c recognizer.{wasm,mjs} persistence.mjs collection.mjs school-replay.{wasm,mjs} math.{wasm,mjs}
    echo "wasm_gzip_bytes=$(gzip -9nc recognizer.wasm | wc -c)"
    echo "math_wasm_gzip_bytes=$(gzip -9nc math.wasm | wc -c)"
} | tee "$out/build.txt"
size=$(wc -c < "$out/recognizer.wasm")
if (( size > max_bytes )); then
    echo "recognizer.wasm is $size bytes, above the ADR 0050 budget of $max_bytes" >&2
    exit 1
fi
