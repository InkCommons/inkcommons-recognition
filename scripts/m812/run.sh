#!/usr/bin/env bash
# M8.12 remote run (eval/thresholds/m8.12.toml): fine-tune the M8.11d r05
# models. Started with setsid from <workdir>/repo after ../watch.sh. Writes
# ../pids first, then ../platform.log, ../progress.log, ../outputs.sha256
# and ../done.
#
# The 18 jobs of ../jobs.tsv (pair and context models of arms c1, v_new and
# v_mix, seeds 7, 8 and 9), two at a time, each with --init the M8.11d r05
# model of its seed, --keep last, 5 epochs at rate 2e-4 and --mix the real
# features at 0.05: c1 on the grammar 1 features (v1), v_new on the
# grammar 3 features (v2, context models --extend-classes yes), v_mix as
# v_new with --replay the M8.11d features at 0.25. The second stage
# (amendment 1, stage.sh --order) runs the 6 jobs of v_order: v_mix on the
# order corpus. Every process runs under
# nice -n 19; at most 8 threads (two trainers with 1 Julia thread, 3 BLAS
# threads and 1 GC thread each). Resumable: finished models are skipped.
# Only features are staged: no ink, and nothing is scored here.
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
set +e
log() { echo "$* $(date -u)" >> "$top/progress.log"; }
start_kib=$(awk '/MemAvailable/ { print $2 }' /proc/meminfo)
log "start MemAvailable $start_kib KiB"
(( start_kib >= 12 * 1024 * 1024 )) || { echo "MemAvailable below 12 GiB, not starting" >&2; exit 1; }
(cd "$top" && sha256sum --quiet -c inputs.sha256) || { echo "input hash mismatch, not starting" >&2; exit 1; }
! find "$top" \( -name '*.inkml' -o -name '*.zip' \) -print -quit | grep -q . ||
  { echo "ink or archive staged, not starting" >&2; exit 1; }
{
  date -u; cat "$top/COMMIT"; grep -m1 "model name" /proc/cpuinfo; nproc; "$JULIA" --version
} > "$top/platform.log"
export OPENBLAS_NUM_THREADS=3
nice -n 19 "$JULIA" -t1,0 --gcthreads=1 --project=ml -e 'using Pkg; Pkg.instantiate(); Pkg.precompile()'
sha256sum ml/Manifest.toml >> "$top/platform.log"
available() { awk '/MemAvailable/ { print $2 }' /proc/meminfo; }
wait_memory() { while (( $(available) < 9000000 )); do sleep 15; done; }
f=$top/features
w=models/m8.12
status=0
mkdir -p "$w"
running=()
while read -r kind arm seed; do
  out=$w/$arm/$seed/$kind
  [ -e "$out/run.json" ] && { log "skipped $kind $arm $seed (trained)"; continue; }
  rm -rf "$out"; mkdir -p "$(dirname "$out")"
  if (( ${#running[@]} >= 2 )); then wait "${running[0]}" || status=1; running=("${running[@]:1}"); fi
  wait_memory
  batch=256; [ "$kind" = pairs ] && batch=1024
  features=$f/v2; extra=()
  case $arm in
    c1) features=$f/c1 ;;
    v_new) [ "$kind" = context ] && extra=(--extend-classes yes) ;;
    v_mix) [ "$kind" = context ] && extra=(--extend-classes yes)
           extra+=(--replay "$f/replay" --replay-share 0.25) ;;
    # Amendment 1: v_mix on the order corpus (second stage, stage.sh --order).
    v_order) features=$f/order
             [ "$kind" = context ] && extra=(--extend-classes yes)
             extra+=(--replay "$f/replay" --replay-share 0.25) ;;
    *) log "unknown arm $arm"; status=1; continue ;;
  esac
  nice -n 19 "$JULIA" -t1,0 --gcthreads=1 --startup-file=no --heap-size-hint=4G --project=ml \
    ml/scripts/stroke_model.jl "$kind" --features "$features" --out "$out" --seed "$seed" \
    --threads 3 --batch-size "$batch" --epochs 5 --rate 0.0002 --keep last \
    --init "$top/init/$seed/$kind/$kind.safetensors" --mix "$f/real" --mix-share 0.05 \
    "${extra[@]}" > "$out.log" 2>&1 < /dev/null &
  running+=("$!")
  echo "julia $! $kind $arm $seed" >> "$top/pids"
  log "started $kind $arm $seed"
  sleep 30
done < "$top/jobs.tsv"
for p in "${running[@]}"; do wait "$p" || status=1; done
(cd "$w" && find . -type f -print0 | sort -z | xargs -0 sha256sum) > "$top/outputs.sha256"
log "finished status $status"
[ "$status" = 0 ]
