#!/usr/bin/env bash
# M8.12: runs on the synthetic-only host from the archived repository
# (~/inkcommons-m812-gen/repo). Started by generate.sh; do not run by hand.
# Waits for MemAvailable >= 12 GiB, builds with THREADS jobs under nice 19,
# generates the corpus and its pair features, writes ../outputs.sha256 and
# ../status. A watcher pauses the process group below 6 GiB available and
# resumes it above 8 GiB.
set -euo pipefail
threads=${THREADS:-4}
avail() { awk '/MemAvailable/ { print $2 }' /proc/meminfo; }
echo $$ > ../pid
until (( $(avail) >= 12 * 1024 * 1024 )); do sleep 30; done
pgid=$(ps -o pgid= $$ | tr -d ' ')
(
  while [ ! -e ../done ]; do
    if (( $(avail) < 6 * 1024 * 1024 )); then
      kill -STOP -- "-$pgid"; echo "paused $(date -u +%FT%TZ)" >> ../watch.log
      until (( $(avail) > 8 * 1024 * 1024 )); do sleep 10; done
      kill -CONT -- "-$pgid"; echo "resumed $(date -u +%FT%TZ)" >> ../watch.log
    fi
    sleep 10
  done
) &
trap 'touch ../done' EXIT
export CARGO_HOME=$PWD/../cargo CARGO_TARGET_DIR=$PWD/../target CARGO_BUILD_JOBS=$threads
nix --extra-experimental-features 'nix-command flakes' shell nixpkgs#cargo nixpkgs#rustc nixpkgs#gcc -c \
  nice -n 19 cargo build --release --locked -p inkcommons-synth -p inkcommons-eval
# The M8.12 corpus; c1's corpus (the same config with grammar 1); the
# order corpus (amendment 1: the same config with [order]); the V1n set
# (the V1 config at this engine). Pair features for the first three.
nice -n 19 ../target/release/inksynth math --out data/generated/math-m812 --config data/synth/math-m812.toml
nice -n 19 ../target/release/inkrec math-pairs data/generated/math-m812 data/generated/math-m812-pairs
nice -n 19 ../target/release/inksynth math --out data/generated/math-m812-c1 --config data/synth/math-m812-c1.toml
nice -n 19 ../target/release/inkrec math-pairs data/generated/math-m812-c1 data/generated/math-m812-c1-pairs
nice -n 19 ../target/release/inksynth math --out data/generated/math-m812-order --config data/synth/math-m812-order.toml
nice -n 19 ../target/release/inkrec math-pairs data/generated/math-m812-order data/generated/math-m812-order-pairs
nice -n 19 ../target/release/inksynth math --out data/generated/math-v1-e812 --config data/synth/math.toml
(cd data/generated && find math-m812 math-m812-pairs math-m812-c1 math-m812-c1-pairs \
  math-m812-order math-m812-order-pairs math-v1-e812 \
  -type f -print0 | sort -z | xargs -0 sha256sum) > ../outputs.sha256
echo ok > ../status
