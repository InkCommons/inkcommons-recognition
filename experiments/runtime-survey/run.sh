#!/usr/bin/env bash
# Run from this workspace so Cargo picks up .cargo/config.toml.
set -euo pipefail
export LC_ALL=C RAYON_NUM_THREADS=1 CANDLE_NUM_THREADS=1
out=${1:?usage: ./run.sh OUTPUT_DIRECTORY CPU [bilstm|conv]}
cpu=${2:?specify a logical CPU for taskset}
model=${3:-bilstm}
case "$model" in
    bilstm)
        model_flags=(--features bilstm)
        shape='layers=3 directions=2 channels=3 hidden=64 classes=160 stroke_interval=25'
        ;;
    conv)
        model_flags=()
        shape='channels=4 width=5 hidden=64 classes=64'
        ;;
    *) echo "Unknown model: $model" >&2; exit 1 ;;
esac
warmup=50 count=101
trials=3
target=wasm32-unknown-unknown
mkdir -p "$out"
weights="$out/$model.safetensors"

{
    date -u
    uname -smr
    grep -m1 'model name' /proc/cpuinfo
    rustc -Vv
    cargo -V
    wasm-bindgen --version
    node -p 'process.version + " V8 " + process.versions.v8'
    if command -v wasm-opt >/dev/null; then wasm-opt --version; else echo 'no wasm-opt'; fi
    echo "cpu=$cpu trials=$trials warmup=$warmup samples=$count input_seed=11 weight_seed=7"
    echo "model=$model points=500 $shape dtype=f32"
    echo "target=$target profile=release node=--no-liftoff RAYON_NUM_THREADS=1 CANDLE_NUM_THREADS=1"
    sha256sum .cargo/config.toml Cargo.toml Cargo.lock src/*.rs src/bilstm/*.rs examples/*.rs bench.mjs run.sh
} > "$out/manifest.txt"

backends=(hand burn candle tract)
for name in "${backends[@]}"; do
    flags=("${model_flags[@]}")
    if [[ $name != hand ]]; then flags+=(--features "$name"); fi
    cargo build --locked --release --target-dir target/native --example native "${flags[@]}"
    cp target/native/release/examples/native "$out/$name"
    cargo build --locked --release --target-dir target --lib --target "$target" "${flags[@]}"
    raw="target/$target/release/runtime_survey.wasm"
    if [[ $name == burn ]]; then
        cp "$raw" "$out/burn.raw.wasm"
        wasm-bindgen --target web --no-typescript --out-dir "$out" --out-name burn "$raw"
        mv "$out/burn.js" "$out/burn.mjs"
        mv "$out/burn_bg.wasm" "$out/burn.wasm"
        wc -c "$out/burn.raw.wasm" "$out/burn.mjs" >> "$out/manifest.txt"
    else
        cp "$raw" "$out/$name.wasm"
    fi
    if command -v wasm-opt >/dev/null; then
        wasm-opt -O3 --all-features "$out/$name.wasm" -o "$out/$name.opt.wasm"
    fi
done
"$out/hand" generate "$weights"
sha256sum "$weights" >> "$out/manifest.txt"

# Compare all logits and the actual token vectors in separate processes so
# the saved arrays never contribute to the peak memory of the timed runs.
expected='6b231a1a f962781b *'
if [[ $model == bilstm ]]; then
    expected='???????? 51135ff0 *'
    {
        for name in "${backends[@]}"; do
            glue=-
            if [[ $name == burn ]]; then glue="$out/burn.mjs"; fi
            "$out/$name" dump "$weights" "$out/$name.native.f32"
            node --no-liftoff bench.mjs "$out/$name.wasm" "$glue" "$weights" dump "$out/$name.wasm.f32"
            for kind in native wasm; do
                "$out/hand" compare "$out/hand.native.f32" "$out/$name.$kind.f32"
            done
            if command -v wasm-opt >/dev/null; then
                node --no-liftoff bench.mjs "$out/$name.opt.wasm" "$glue" "$weights" dump "$out/$name.opt.f32"
                "$out/hand" compare "$out/hand.native.f32" "$out/$name.opt.f32"
            fi
        done
    } | tee "$out/parity.txt"
fi

measure() {
    local label=$1
    shift
    local result
    result=$(/usr/bin/time -f 'peak_rss_KiB=%M' -o "$out/rss.txt" taskset -c "$cpu" "$@" "$weights" "$warmup" "$count")
    if [[ $result != $expected ]]; then
        echo "Unexpected logits or CTC tokens for $label: $result" >&2
        exit 1
    fi
    echo "trial=$trial $label $result $(cat "$out/rss.txt")"
}

{
    for ((trial = 1; trial <= trials; trial++)); do
        for name in "${backends[@]}"; do
            glue=-
            if [[ $name == burn ]]; then glue="$out/burn.mjs"; fi
            measure "$name/native" "$out/$name"
            measure "$name/wasm" node --no-liftoff bench.mjs "$out/$name.wasm" "$glue"
            if command -v wasm-opt >/dev/null; then
                measure "$name/opt" node --no-liftoff bench.mjs "$out/$name.opt.wasm" "$glue"
            fi
        done
    done
} | tee "$out/results.txt"
