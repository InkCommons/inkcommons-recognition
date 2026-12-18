#!/usr/bin/env bash
# M7.7d: train the M7.7c recipe (ml/recipes/m7.7c.toml, unchanged) for
# seeds 7, 17 and 27, one after another, on a shared host. Run from the work
# directory holding ml/, scripts/, features/ (the M7.7c cache), env/ (Julia
# environment with JSON 1.13.4) and SHA256SUMS:
#
#   scripts/m77d-train.sh COMMIT
#
# - verifies every input against SHA256SUMS and MemAvailable >= 12 GiB
#   before starting;
# - writes ./pids at launch (this script and the memory watcher), then adds
#   each trainer's PID as it starts;
# - each seed runs under nice 19 with 2 Julia threads, 6 BLAS threads and
#   1 GC thread (option 2: 9 compute threads <= 10) into output-SEED/;
# - the trainer pauses itself between minibatches below 6 GiB MemAvailable;
#   the watcher also sends SIGSTOP below 6 GiB and SIGCONT above 7 GiB;
# - option 1 (<= 4 threads): `echo 1 > blas-threads` takes effect at the
#   next minibatch (2 Julia + 1 BLAS + 1 GC = 4).
set -euo pipefail
commit=$1
recipe=ml/recipes/m7.7c.toml
min_kib=6291456 resume_kib=7340032 start_kib=12582912
avail() { awk '/^MemAvailable:/ {print $2}' /proc/meminfo; }
sha256sum -c --quiet SHA256SUMS || { echo "input hash mismatch, not starting" >&2; exit 1; }
[ "$(avail)" -ge "$start_kib" ] || { echo "MemAvailable below 12 GiB, not starting" >&2; exit 1; }
[ -e blas-threads ] || echo 6 > blas-threads
export JULIA_NUM_THREADS=${JULIA_THREADS:-2} OPENBLAS_NUM_THREADS=6 JULIA_NUM_PRECOMPILE_TASKS=1
export INKCOMMONS_MIN_AVAILABLE_KIB=$min_kib INKCOMMONS_BLAS_THREADS_FILE=$PWD/blas-threads
export JULIA_DEPOT_PATH=${JULIA_DEPOT_PATH:-$PWD/depot}

touch running
(
  stopped=0
  while [ -e running ]; do
    a=$(avail)
    t=$(cat current-trainer 2>/dev/null || true)
    if [ -n "$t" ] && kill -0 "$t" 2>/dev/null; then
      if [ "$stopped" = 0 ] && [ "$a" -lt "$min_kib" ]; then
        kill -STOP "$t"; stopped=1; echo "$(date -u +%FT%TZ) paused $t at $a KiB" >> watcher.log
      elif [ "$stopped" = 1 ] && [ "$a" -ge "$resume_kib" ]; then
        kill -CONT "$t"; stopped=0; echo "$(date -u +%FT%TZ) resumed $t at $a KiB" >> watcher.log
      fi
    else
      stopped=0
    fi
    echo "$(date -u +%FT%TZ) $a" >> memory.log
    sleep 5
  done
) &
watcher=$!
printf 'script %s\nwatcher %s\n' $$ "$watcher" > pids

status=0
for seed in 7 17 27; do
  nice -n 19 julia --threads="$JULIA_NUM_THREADS" --gcthreads=1 --startup-file=no \
    --heap-size-hint=4G --project=env ml/scripts/m77b.jl "$recipe" features "output-$seed" \
    "$commit" "$seed" > "train-$seed.log" 2>&1 &
  trainer=$!
  echo "$trainer" > current-trainer
  printf 'trainer-%s %s\n' "$seed" "$trainer" >> pids
  wait "$trainer" || { status=$?; echo "seed $seed failed with $status" >&2; break; }
done
rm -f running current-trainer
wait "$watcher" || true
exit "$status"
