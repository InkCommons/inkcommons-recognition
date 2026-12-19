#!/usr/bin/env bash
# M8.11e: runs on the synthetic-only host from the archived repository
# (~/inkcommons-m811e-gen/repo). Started by generate.sh; do not run by hand.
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
nice -n 19 ../target/release/inksynth math --out data/generated/math-m811e --config data/synth/math-m811e.toml
nice -n 19 ../target/release/inkrec math-pairs data/generated/math-m811e data/generated/math-m811e-pairs
(cd data/generated && find math-m811e math-m811e-pairs -type f -print0 | sort -z | xargs -0 sha256sum) > ../outputs.sha256
echo ok > ../status
