#!/usr/bin/env bash
# M2.9 on WULFENIX (ml/recipes/m2.9.toml). Started with setsid and nice 19
# from ~/inkcommons-m29/repo, after ../watch.sh. At most 10 threads: nine
# single-threaded training processes (3 seeds x 3 arms), then at most 8
# single-threaded inkrec workers. Writes ../pids, ../platform.log,
# ../progress.log and ../done.
#
# Resumable: the host may be switched off at any time. Each arm and seed
# is one unit. A finished unit has models/m29/status/<seed>-<arm>; an
# unfinished one is deleted and trained again from its seed, which gives
# the same result. A seed is complete when its three units are, and
# models/m29/status/<seed> is then written for the local follower
# (follow.sh), which copies it back. Validation and test scoring resume
# the same way per split. Run this script again to resume.
source ../env.sh
top=$(cd .. && pwd)
trap 'touch "$top/done"' EXIT
rm -f "$top/done"
g=data/generated m=models/m29 base=models/m28
{
  echo "pgid $(ps -o pgid= $$ | tr -d ' ')"
  echo "run $$"
} >> "$top/pids"
# Start only with MemAvailable >= 12 GiB, readable memory pressure for the
# watcher, and room on the nearly full disk.
start_kib=$(awk '/MemAvailable/ { print $2 }' /proc/meminfo)
free_kib=$(df -Pk "$top" | awk 'NR == 2 { print $4 }')
echo "start $(date -u): MemAvailable $start_kib KiB, $(grep full /proc/pressure/memory), load $(cut -d' ' -f1 /proc/loadavg), free disk $free_kib KiB" >> "$top/progress.log"
(( start_kib >= 12 * 1024 * 1024 )) || { echo "MemAvailable below 12 GiB, not starting" >&2; exit 1; }
[ -r /proc/pressure/memory ] || { echo "no PSI: the watcher cannot pause on pressure" >&2; exit 1; }
(( free_kib >= 5 * 1024 * 1024 )) || { echo "less than 5 GiB free on disk, not starting" >&2; exit 1; }
(cd "$top" && sha256sum --quiet -c inputs.sha256)
# No private data on this host: the only ink is synthetic (data/generated)
# or committed test fixtures, and no input path names a private directory.
unexpected=$(comm -23 <(find . \( -path ./data/generated -o -path ./.julia -o -path ./target \) -prune -o -name "*.inkml" -print | sed "s|^./||" | sort) \
  <(git ls-files "*.inkml" | sort) | head -1)
[ -z "$unexpected" ] || { echo "unexpected ink outside data/generated: $unexpected" >&2; exit 1; }
! grep -q -e inkcommons-private -e /captures/ "$top/inputs.sha256" || { echo "private input listed" >&2; exit 1; }
{
  date -u; git rev-parse HEAD; grep -m1 'model name' /proc/cpuinfo
  julia --version; rustc -V; cargo -V
} >> "$top/platform.log"
if [ ! -x target/release/inkrec ] || [ ! -e target/release/libinkcommons_preprocess_ffi.so ]; then
  cargo build --quiet --locked --release -j4 -p inkcommons-eval -p inkcommons-preprocess-ffi
  # Keep the two artefacts only: the disk is nearly full.
  rm -rf target/release/{deps,build,incremental,.fingerprint,examples} "$CARGO_HOME/registry" "$CARGO_HOME/git"
fi
julia -t1,0 --project=ml -e 'using Pkg; Pkg.instantiate(); Pkg.precompile()'
sha256sum ml/Manifest.toml target/release/inkrec target/release/libinkcommons_preprocess_ffi.so >> "$top/platform.log"
echo "built $(date -u), $(du -sh "$top" | cut -f1) in $top" >> "$top/progress.log"
available() { awk '/MemAvailable/ { print $2 }' /proc/meminfo; }
wait_memory() { while (( $(available) < 9000000 )); do sleep 15; done; }
mkdir -p "$m/logs" "$m/status"
train() { # seed arm
  local seed=$1 arm=$2
  julia -t1,0 --gcthreads=1 --project=ml ml/scripts/m29.jl \
    "$g/m24c/tablet" "$g/m28/robust" "$g/m29/robust" "$g/m27b/numeric" "$g/m29/numeric" \
    "$g/m26b/special" "$g/m29/special" "$g/plucoll" "$g/m24c/nluk.txt" data/texts.toml \
    "$base" "$m" "$seed" "$arm" > "$m/logs/$seed-$arm.log" 2>&1 &&
    sha256sum "$m/$seed/$arm/model.safetensors" > "$m/status/$seed-$arm" &&
    echo "trained $seed $arm $(date -u)" >> "$top/progress.log" &&
    seed_done "$seed"
}
seed_done() {
  [ -e "$m/status/$1-control" ] && [ -e "$m/status/$1-delayed" ] && [ -e "$m/status/$1-start" ] &&
    touch "$m/status/$1" && echo "seed $1 complete $(date -u)" >> "$top/progress.log"
  return 0
}
jobs=()
for seed in 7 17 27; do
  for arm in control delayed start; do
    [ -e "$m/status/$seed-$arm" ] && { echo "kept $seed $arm" >> "$top/progress.log"; continue; }
    rm -rf "${m:?}/$seed/$arm"
    wait_memory
    train "$seed" "$arm" &
    jobs+=("$!")
    echo "julia $! $seed $arm" >> "$top/pids"
    sleep 60
  done
done
status=0
for job in "${jobs[@]}"; do wait "$job" || status=1; done
for seed in 7 17 27; do seed_done "$seed"; done
echo "training finished $(date -u) status $status" >> "$top/progress.log"
[ "$status" = 0 ]
pairs() {
  for seed in 7 17 27; do
    echo "baseline/$seed=$base/$seed/robust/model.safetensors"
    for arm in control delayed start; do echo "$arm/$seed=$m/$seed/$arm/model.safetensors"; done
  done
}
mapfile -t models < <(pairs)
score() {
  [ -e "$m/status/scores-$1" ] && { echo "kept scores-$1" >> "$top/progress.log"; return 0; }
  rm -rf "${m:?}/scores-$1"
  scripts/m29-score.sh "$1" "$m/scores-$1" 8 models/m24c/lm "$g/m24c/tablet" \
    "$g/m26b/special" "$g/plucoll" "$g/m28/numeric-eval" "$g/m28" "$g/m29" "${models[@]}" \
    > "$m/logs/score-$1.log" 2>&1
  touch "$m/status/scores-$1"
  echo "$1 scored $(date -u)" >> "$top/progress.log"
}
score valid
# The choice is frozen before any test ink is read.
julia -t1,0 --project=ml ml/scripts/m29_select.jl "$m/scores-valid" "$m/choice.json" > "$m/logs/select.log" 2>&1
cat "$m/logs/select.log" >> "$top/progress.log"
score test
(cd "$m" && find . -type f ! -name outputs.sha256 -print0 | sort -z | xargs -0 sha256sum) > "$m/outputs.sha256"
echo "finished $(date -u)" >> "$top/progress.log"
