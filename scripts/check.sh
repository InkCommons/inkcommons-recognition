#!/usr/bin/env bash
# Runs the same checks as CI. Usage: ./scripts/check.sh [--no-julia]
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n== %s\n' "$*"; }

step "Rust format"
cargo fmt --all -- --check

step "Clippy"
cargo clippy --workspace --all-targets --features inkcommons-inkml/profile --locked -- -D warnings

step "Rust tests"
cargo test --workspace --locked
cargo test --locked -p inkcommons-recognizer -p inkcommons-inkml --features inkcommons-inkml/profile

step "WebAssembly build"
cargo build --locked --target wasm32-unknown-unknown -p inkcommons-recognizer -p inkcommons-inkml
cargo build --locked --target wasm32-unknown-unknown -p inkcommons-recognizer -p inkcommons-inkml --features inkcommons-inkml/profile

step "Dataset manifest"
cargo run --quiet --locked -p inkcommons-eval -- check-datasets data/datasets.toml
cargo run --quiet --locked -p inkcommons-eval -- check-texts data/texts.toml

step "Synthetic corpus smoke test"
mkdir -p data/generated
synth_dir=$(mktemp -d data/generated/check.XXXXXXXX)
trap 'rm -rf -- "$synth_dir"' EXIT
cargo run --quiet --locked -p inkcommons-synth -- --config data/synth/default.toml \
  --texts data/texts.toml --out "$synth_dir/corpus" --limit 20
test -s "$synth_dir/corpus/manifest.json"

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
  step "Rust preprocessing library for Julia"
  cargo build --locked -p inkcommons-preprocess-ffi --release --target-dir target

  step "Julia tests"
  INKCOMMONS_REQUIRE_PREPROCESS=1 julia --project=ml -e 'using Pkg; Pkg.resolve(); Pkg.test()'
fi

printf '\nAll checks passed.\n'
