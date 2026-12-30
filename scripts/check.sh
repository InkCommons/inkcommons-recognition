#!/usr/bin/env bash
# Runs the same checks as CI. Usage: ./scripts/check.sh [--no-julia]
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n== %s\n' "$*"; }

step "ADR numbers"
# Each ADR number belongs to one file: docs/adr/NNNN-title.md.
duplicates=$(find docs/adr -maxdepth 1 -name '[0-9][0-9][0-9][0-9]-*.md' -printf '%f\n' |
  cut -c1-4 | sort | uniq -d)
if [ -n "$duplicates" ]; then
  for number in $duplicates; do
    echo "ADR $number is used by more than one file:" >&2
    find docs/adr -maxdepth 1 -name "$number-*.md" | sort >&2
  done
  exit 1
fi

step "Rust format"
cargo fmt --all -- --check

step "Clippy"
cargo clippy --workspace --all-targets --locked \
  --features inkcommons-inkml/profile,inkcommons-gesture/serde -- -D warnings

step "Rust tests"
cargo test --workspace --locked
cargo test --locked -p inkcommons-trace --example recovery
cargo test --locked -p inkcommons-recognizer -p inkcommons-inkml -p inkcommons-gesture \
  --features inkcommons-inkml/profile,inkcommons-gesture/serde

step "WebAssembly build"
cargo build --locked --target wasm32-unknown-unknown \
  -p inkcommons-recognizer -p inkcommons-inkml -p inkcommons-gesture -p inkcommons-math
cargo build --locked --target wasm32-unknown-unknown \
  -p inkcommons-recognizer -p inkcommons-inkml -p inkcommons-gesture -p inkcommons-math \
  --features inkcommons-inkml/profile,inkcommons-gesture/serde

cargo build --locked --target wasm32-unknown-unknown -p inkcommons-wasm --example offline
cargo build --locked --target wasm32-unknown-unknown -p inkcommons-trace --example trace
cargo build --locked --target wasm32-unknown-unknown -p inkcommons-wasm --example graphometry
cargo build --locked --target wasm32-unknown-unknown -p inkcommons-wasm --example graphometry

step "WebAssembly package and native parity in Node"
./scripts/build-wasm.sh target/wasm
# Graphometry is backend only (ADR 0043): nothing of it may reach the site package.
if ls target/wasm | grep -i graphometry; then
  echo "graphometry files in the site Wasm package (ADR 0043, backend only)" >&2
  exit 1
fi
cargo run --quiet --locked -p inkcommons-wasm --example smoke | node crates/wasm/js/smoke.mjs target/wasm
cargo run --quiet --locked -p inkcommons-wasm --example math_smoke | node crates/wasm/js/math-smoke.mjs target/wasm
# Page analysis with host overrides (#324), debug build of the page exports.
cargo build --quiet --locked --target wasm32-unknown-unknown -p inkcommons-wasm --features page
cargo run --quiet --locked -p inkcommons-wasm --example page_smoke |
  node crates/wasm/js/page-smoke.mjs target/wasm32-unknown-unknown/debug/inkcommons_wasm.wasm
# Page analysis: the same layouts natively and in WebAssembly on the M5.2
# pages, the sketch, the synthetic negatives (#322) and the ruled pages (#323).
page_probe=$(mktemp)
cargo run --quiet --locked -p inkcommons-synth --example pages -- --probe >"$page_probe"
PAGE_RUNS=1 node crates/wasm/js/pages.mjs target/wasm32-unknown-unknown/debug/inkcommons_wasm.wasm <"$page_probe"
rm -f -- "$page_probe"
# Page edits (#325): asynchronous host with stale replies, and the latency
# replay harness, on one synthetic page with a small seeded model.
page_fixture=$(mktemp)
cargo run --quiet --locked -p inkcommons-synth --example page_replay -- emit small "$page_fixture" 1
node crates/wasm/js/page-host-test.mjs target/wasm32-unknown-unknown/debug/inkcommons_wasm.wasm "$page_fixture"
node crates/wasm/js/page-replay.mjs target/wasm32-unknown-unknown/debug/inkcommons_wasm.wasm "$page_fixture" 1
# The packaged page API (ADR 0050) on the same page.
node crates/wasm/js/page-api-test.mjs target/wasm "$page_fixture"
rm -f -- "$page_fixture"
# Graphometry measurements: same JSON from the native example and the Wasm module.
cargo build --quiet --locked -p inkcommons-graphometry --example measure
node crates/graphometry/js/wasm-parity.mjs \
  target/wasm32-unknown-unknown/debug/examples/graphometry.wasm target/debug/examples/measure

step "Dataset and model registers"
cargo run --quiet --locked -p inkcommons-eval -- check-datasets data/datasets.toml
cargo run --quiet --locked -p inkcommons-eval -- check-models data/models.toml
cargo run --quiet --locked -p inkcommons-eval -- check-texts data/texts.toml
for register in data/texts-numeric.toml data/texts-numeric-eval.toml data/formulas.toml; do
  cargo run --quiet --locked -p inkcommons-eval -- check-texts "$register"
done

step "Text prompt pools"
# Every offered prompt fits the model alphabet and its reading type.
cargo run --quiet --locked -p inkcommons-eval -- text-prompts data/prompts/text-v2 "$(mktemp)" >/dev/null
cargo run --quiet --locked -p inkcommons-eval -- multiline-prompts data/prompts/multiline-v1.toml "$(mktemp)" >/dev/null
cargo run --quiet --locked -p inkcommons-eval -- line-prompts data/prompts/line-heldout-v1.toml "$(mktemp)" >/dev/null

step "Synthetic corpus smoke test"
mkdir -p data/generated
synth_dir=$(mktemp -d data/generated/check.XXXXXXXX)
trap 'rm -rf -- "$synth_dir"' EXIT
cargo run --quiet --locked -p inkcommons-gesture --example school_replay -- été "$synth_dir/school"
node crates/wasm/js/school-replay-test.mjs target/wasm "$synth_dir/school"
cargo run --quiet --locked -p inkcommons-synth -- --config data/synth/default.toml \
  --texts data/texts.toml --out "$synth_dir/corpus" --limit 20
test -s "$synth_dir/corpus/manifest.json"
# TTA (ADR 0053): inkrec batch --tta and the Wasm option on synthetic lines,
# with the seeded smoke model.
cargo run --quiet --locked -p inkcommons-wasm --example smoke > "$synth_dir/smoke.json"
node crates/wasm/js/tta-parity.mjs --model "$synth_dir/smoke.json" "$synth_dir/tiny"
tta_runs=()
for split in train valid; do
  for n in 3 5; do
    cargo run --quiet --locked -p inkcommons-eval -- batch "$synth_dir/tiny/model.safetensors" \
      "$synth_dir/corpus" "$split" "$synth_dir/$split-tta$n" --tta "$n" --beam 16 >/dev/null
    tta_runs+=("$synth_dir/$split-tta$n:$n")
  done
done
node crates/wasm/js/tta-parity.mjs target/wasm "$synth_dir/tiny" "$synth_dir/corpus" "${tta_runs[@]}"
cargo run --quiet --locked -p inkcommons-synth -- images --seed 42 --limit 20 --out "$synth_dir/images"
cargo run --quiet --locked -p inkcommons-eval -- image-features "$synth_dir/images" "$synth_dir/features"
test -s "$synth_dir/features/train.bin"
test -s "$synth_dir/features/valid.bin"
test ! -e "$synth_dir/features/test.bin"
cargo run --quiet --locked -p inkcommons-eval -- build-lm data/texts.toml "$synth_dir/lm"
cargo run --quiet --locked -p inkcommons-synth -- math --out "$synth_dir/math" --limit 20
test -s "$synth_dir/math/manifest.json"
# Page corpus: written, scored on dev, and the test split refused without a reading.
cargo run --quiet --locked -p inkcommons-synth -- pages --out "$synth_dir/pages" --dev 16 --test 8
cargo run --quiet --locked -p inkcommons-eval -- page-score "$synth_dir/pages" dev >/dev/null
if cargo run --quiet --locked -p inkcommons-eval -- page-score "$synth_dir/pages" test >/dev/null 2>&1; then
  echo "page-score read the test split without --allow-test" >&2
  exit 1
fi
# Document corpus: written with images, scored on train, and the test split
# refused without a reading.
cargo run --quiet --locked -p inkcommons-synth -- documents --out "$synth_dir/documents" --train 12 --valid 4 --test 4 --render train
cargo run --quiet --locked -p inkcommons-eval -- page-score "$synth_dir/documents" train >/dev/null
if cargo run --quiet --locked -p inkcommons-eval -- page-score "$synth_dir/documents" test >/dev/null 2>&1; then
  echo "page-score read the document test split without --allow-test" >&2
  exit 1
fi
cargo run --quiet --locked -p inkcommons-eval -- math-symbols "$synth_dir/math" "$synth_dir/math-symbols"
# No formula of a real prompt list in the synthetic maths pool, and the
# language models built without any held-out text.
cargo run --quiet --locked -p inkcommons-eval -- held-out-check --math "$synth_dir/math" --lm "$synth_dir/lm"
test -s "$synth_dir/math-symbols/train.f32"
cargo run --quiet --locked -p inkcommons-eval -- math-pairs "$synth_dir/math" "$synth_dir/math-pairs"
test -s "$synth_dir/math-pairs/train.pairs.f32"
# Synthetic ink only: no registered dataset behind the features (training gate).
[[ $(tr -d ' \n' < "$synth_dir/math-pairs/manifest.json") == \
  *'"dataset_sources":{"test":[],"train":[],"valid":[]}'* ]]
cargo run --quiet --locked -p inkcommons-synth -- math-capture --out "$synth_dir/math-capture" \
  --prompts m04,m24,m36 --seed 7
diff -r "$synth_dir/math-capture" crates/corpora/tests/data/math-capture/licensed
cargo run --quiet --locked -p inkcommons-synth -- math-capture --list 2 --out "$synth_dir/math-capture-dev" \
  --prompts d13,d37 --seed 5 --hand ecole --input stylus-screen --guides 40 --times
diff -r "$synth_dir/math-capture-dev" crates/corpora/tests/data/math-capture/dev
cargo run --quiet --locked -p inkcommons-synth -- math-capture --list eval --out "$synth_dir/math-capture-eval" \
  --prompts e03,e17,e29 --seed 9 --hand ecole --input finger --guides 36
diff -r "$synth_dir/math-capture-eval" crates/corpora/tests/data/math-capture/eval
cargo run --quiet --locked -p inkcommons-synth -- multiline-capture --out "$synth_dir/multiline-fr" \
  --prompts p01,p09,p08 --seed 3 --hand ecole --input stylus-screen --stroke-lines
diff -r "$synth_dir/multiline-fr" crates/corpora/tests/data/multiline-capture/fr
cargo run --quiet --locked -p inkcommons-synth -- multiline-capture --out "$synth_dir/multiline-en" \
  --prompts p17,p25 --seed 5 --input finger --guides 36
diff -r "$synth_dir/multiline-en" crates/corpora/tests/data/multiline-capture/en
cargo run --quiet --locked -p inkcommons-synth -- multiline-capture --out "$synth_dir/multiline-unlicensed" \
  --prompts p01 --seed 9 --no-licence
diff -r "$synth_dir/multiline-unlicensed" crates/corpora/tests/data/multiline-capture/unlicensed
# The inbox tests read capture ZIPs written by the site's own writer.
node crates/wasm/js/site-capture-zips.mjs "$synth_dir/site-zips"
diff -r "$synth_dir/site-zips" crates/inbox/tests/data/site
# The inbox page's ink geometry: pressure width and line boxes.
node crates/inbox/js/ink-geometry-test.mjs
node crates/inbox/js/zip-batch-test.mjs

step "Fixtures up to date"
cargo run --quiet --locked -p inkcommons-fixtures
if ! git diff --quiet -- eval/fixtures || [ -n "$(git ls-files --others --exclude-standard eval/fixtures)" ]; then
  echo "eval/fixtures changed: commit the regenerated files" >&2
  git status --short eval/fixtures >&2
  git diff --unified=0 -- eval/fixtures | head -40 >&2
  exit 1
fi

step "No Python"
if git ls-files --cached --others --exclude-standard | grep -E '\.(py|pyi|ipynb)$|(^|/)(pyproject\.toml|requirements[^/]*\.txt|setup\.cfg)$'; then
  echo "Python files are not allowed in this repository (see AGENTS.md rule 7)" >&2
  exit 1
fi

if [ "${1:-}" != "--no-julia" ]; then
  step "Julia tests and Rust model parity"
  ./scripts/check-julia.sh
fi

printf '\nAll checks passed.\n'
