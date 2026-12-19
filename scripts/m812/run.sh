#!/usr/bin/env bash
# M8.12 remote training (eval/thresholds/m8.12-targeted.toml). Started with
# setsid from <workdir>/repo after ../watch.sh. Trains the jobs listed in
# ../jobs.tsv that have no checkpoint yet, two at a time, each under
# nice -n 19 with 1 Julia thread, 3 BLAS threads and 1 GC thread (at most
# 10 threads in all). Writes ../pids first, then ../platform.log,
# ../progress.log, ../outputs.sha256 and ../done. Training only: no real ink
# is staged and nothing is scored here.
top=$(cd .. && pwd)
rm -f "$top/done"
trap 'touch "$top/done"' EXIT
{
  echo "pgid $(ps -o pgid= $$ | tr -d ' ')"
  echo "run $$"
} >> "$top/pids"
# Resolve the Julia binary before env.sh moves HOME: juliaup would
# otherwise install a new Julia under the work directory.
JULIA=$(julia --startup-file=no -e 'print(joinpath(Sys.BINDIR, "julia"))')
source scripts/m812/env.sh
start_kib=$(awk '/MemAvailable/ { print $2 }' /proc/meminfo)
echo "start MemAvailable $start_kib KiB $(date -u)" >> "$top/progress.log"
(( start_kib >= 12 * 1024 * 1024 )) || { echo "MemAvailable below 12 GiB, not starting" >&2; exit 1; }
(cd "$top" && sha256sum --quiet -c inputs.sha256) || { echo "input hash mismatch, not starting" >&2; exit 1; }
! find "$top" -name '*.inkml' -print -quit | grep -q . || { echo "ink staged, not starting" >&2; exit 1; }
! grep -q -e inkcommons-private -e captures -e volunteer "$top/inputs.sha256" ||
  { echo "private input listed, not starting" >&2; exit 1; }
{
  date -u; cat "$top/COMMIT"; grep -m1 "model name" /proc/cpuinfo; nproc; "$JULIA" --version
} > "$top/platform.log"
export OPENBLAS_NUM_THREADS=3
nice -n 19 "$JULIA" -t1,0 --gcthreads=1 --project=ml -e 'using Pkg; Pkg.instantiate(); Pkg.precompile()'
sha256sum ml/Manifest.toml >> "$top/platform.log"
available() { awk '/MemAvailable/ { print $2 }' /proc/meminfo; }
wait_memory() { while (( $(available) < 9000000 )); do sleep 15; done; }
g=data/generated
running=()
status=0
# jobs.tsv: kind arm seed features
while read -r kind arm seed features; do
  [ -z "$kind" ] && continue
  out=models/m8.12/$arm/$seed/$kind
  [ -e "$out/$kind.safetensors" ] && continue
  rm -rf "$out"; mkdir -p "$(dirname "$out")"
  if (( ${#running[@]} >= 2 )); then wait "${running[0]}" || status=1; running=("${running[@]:1}"); fi
  wait_memory
  batch=256; [ "$kind" = pairs ] && batch=1024
  nice -n 19 "$JULIA" -t1,0 --gcthreads=1 --startup-file=no --heap-size-hint=4G --project=ml \
    ml/scripts/stroke_model.jl "$kind" --features "$g/$features" --out "$out" --seed "$seed" \
    --threads 3 --batch-size "$batch" --epochs 40 --patience 6 > "$out.log" 2>&1 &
  running+=("$!")
  echo "julia $! $kind $arm $seed" >> "$top/pids"
  echo "started $kind $arm $seed $(date -u)" >> "$top/progress.log"
  sleep 30
done < "$top/jobs.tsv"
for p in "${running[@]}"; do wait "$p" || status=1; done
echo "trained $(date -u) status $status" >> "$top/progress.log"
(cd models/m8.12 && find . -type f -print0 | sort -z | xargs -0 sha256sum) > "$top/outputs.sha256"
echo "finished $(date -u)" >> "$top/progress.log"
[ "$status" = 0 ]
