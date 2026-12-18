#!/usr/bin/env bash
# M7.7b: train the offline pilot on a shared host. Run from the work
# directory that holds the staged repository files (ml/, the recipe), the
# feature cache and a Julia depot. JULIA_PROJECT_DIR (default ml) may name a
# minimal environment with JSON only (the trainer needs no Flux):
#
#   [RECIPE=ml/recipes/m7.7c.toml] scripts/m77b-train.sh FEATURES OUT COMMIT [--resume]
#
# - checks MemAvailable >= 12 GiB before starting;
# - runs Julia under nice 19 with the recipe's thread counts (2 Julia, 6 BLAS,
#   1 GC thread) and its heap size hint;
# - writes the PIDs of this script, the trainer and the watcher to ./pids at
#   launch;
# - the trainer pauses itself between minibatches below 6 GiB MemAvailable
#   (INKCOMMONS_MIN_AVAILABLE_KIB); a watcher also stops it with SIGSTOP below
#   6 GiB and continues it above 7 GiB, in case memory falls mid-batch;
# - BLAS threads follow ./blas-threads between minibatches.
#
# Option 1 (<= 4 threads, <= 6 GB): `echo 1 > blas-threads` takes effect at the
# next minibatch (2 Julia + 1 BLAS + 1 GC = 4 threads; peak RSS is logged per
# epoch and expected well under 6 GB).
set -euo pipefail
features=$1 out=$2 commit=$3
shift 3
recipe=${RECIPE:-ml/recipes/m7.7b.toml}
min_kib=6291456 resume_kib=7340032 start_kib=12582912
avail() { awk '/^MemAvailable:/ {print $2}' /proc/meminfo; }
[ "$(avail)" -ge "$start_kib" ] || { echo "MemAvailable below 12 GiB, not starting" >&2; exit 1; }
[ -e blas-threads ] || echo 6 > blas-threads
export JULIA_NUM_THREADS=${JULIA_THREADS:-2} OPENBLAS_NUM_THREADS=6 JULIA_NUM_PRECOMPILE_TASKS=1
export INKCOMMONS_MIN_AVAILABLE_KIB=$min_kib INKCOMMONS_BLAS_THREADS_FILE=$PWD/blas-threads
nice -n 19 julia --threads="$JULIA_NUM_THREADS" --gcthreads=1 --startup-file=no \
  --heap-size-hint=4G --project="${JULIA_PROJECT_DIR:-ml}" ml/scripts/m77b.jl "$recipe" "$features" "$out" "$commit" "$@" \
  > train.log 2>&1 &
trainer=$!
(
  stopped=0
  while kill -0 "$trainer" 2>/dev/null; do
    a=$(avail)
    if [ "$stopped" = 0 ] && [ "$a" -lt "$min_kib" ]; then
      kill -STOP "$trainer"; stopped=1; echo "$(date -u +%FT%TZ) paused at $a KiB" >> watcher.log
    elif [ "$stopped" = 1 ] && [ "$a" -ge "$resume_kib" ]; then
      kill -CONT "$trainer"; stopped=0; echo "$(date -u +%FT%TZ) resumed at $a KiB" >> watcher.log
    fi
    echo "$(date -u +%FT%TZ) $a" >> memory.log
    sleep 5
  done
) &
watcher=$!
printf 'script %s\ntrainer %s\nwatcher %s\n' $$ "$trainer" "$watcher" > pids
status=0
wait "$trainer" || status=$?
wait "$watcher" || true
exit "$status"
