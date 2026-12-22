#!/usr/bin/env bash
# M8.11b remote run (eval/thresholds/m8.11b-targeted.toml): synthetic corpora
# and training in one staged run. Started with setsid from <workdir>/repo
# after ../watch.sh. Writes ../pids first, then ../platform.log,
# ../progress.log, ../outputs.sha256 and ../done.
#
# 1. The targeted validation corpus (V5): generated, then pruned to its valid
#    split, which is fetched and read locally.
# 2. One arm at a time (O, S, D, OSD): its corpus with ../bin/inksynth, its
#    pair features with ../bin/inkrec, the ink deleted, then the six jobs of
#    ../jobs.tsv for that arm, two at a time, then its features deleted. This
#    keeps the work directory under about 3 GB.
# Every process runs under nice -n 19; at most 10 threads at a time (one
# generator, or two trainers with 1 Julia thread, 3 BLAS threads and 1 GC
# thread each). Resumable: finished models, corpora and features are kept
# and skipped. Only synthetic data: no real ink is staged and nothing is
# scored here.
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
source scripts/m811b/env.sh
set +e
log() { echo "$* $(date -u)" >> "$top/progress.log"; }
start_kib=$(awk '/MemAvailable/ { print $2 }' /proc/meminfo)
log "start MemAvailable $start_kib KiB"
(( start_kib >= 12 * 1024 * 1024 )) || { echo "MemAvailable below 12 GiB, not starting" >&2; exit 1; }
(cd "$top" && sha256sum --quiet -c inputs.sha256) || { echo "input hash mismatch, not starting" >&2; exit 1; }
! find "$top" -name '*.inkml' -not -path "$top/repo/data/generated/*" -print -quit | grep -q . ||
  { echo "ink staged, not starting" >&2; exit 1; }
! grep -q -e inkcommons-private -e captures -e volunteer "$top/inputs.sha256" ||
  { echo "private input listed, not starting" >&2; exit 1; }
{
  date -u; cat "$top/COMMIT"; grep -m1 "model name" /proc/cpuinfo; nproc; "$JULIA" --version
  sha256sum "$top/bin/inksynth" "$top/bin/inkrec"
} > "$top/platform.log"
export OPENBLAS_NUM_THREADS=3
nice -n 19 "$JULIA" -t1,0 --gcthreads=1 --project=ml -e 'using Pkg; Pkg.instantiate(); Pkg.precompile()'
sha256sum ml/Manifest.toml >> "$top/platform.log"
available() { awk '/MemAvailable/ { print $2 }' /proc/meminfo; }
wait_memory() { while (( $(available) < 9000000 )); do sleep 15; done; }
g=data/generated
w=models/m8.11b
status=0
mkdir -p "$g" "$w/corpora"

# A finished corpus has its manifest; a partial one is removed and redone.
corpus() { # name
  local out=$g/math-m811b-$1-v1
  [ -e "$out/manifest.json" ] && return 0
  rm -rf "$out"
  log "generating $1"
  nice -n 19 "$top/bin/inksynth" math --config "data/synth/math-m811b-$1.toml" --out "$out" > "$out.log" 2>&1
}
features() { # name
  local out=$g/math-m811b-$1-v1-pairs
  [ -e "$out/manifest.json" ] && return 0
  rm -rf "$out"
  log "pair features $1"
  nice -n 19 "$top/bin/inkrec" math-pairs "$g/math-m811b-$1-v1" "$out" > "$out.log" 2>&1
}

# 1. V5: keep the valid split (hand anglaise) and the manifest only.
v5=$g/math-m811b-valid-v1
if [ ! -e "$v5/READY" ]; then
  corpus valid || { log "failed: corpus valid"; exit 1; }
  rm -rf "$v5/train" "$v5/test"
  touch "$v5/READY"
  log "ready valid"
fi

# 2. Arms, one at a time.
for arm in o s d osd; do
  mapfile -t jobs < <(awk -v a="$arm" '$2 == a' "$top/jobs.tsv")
  todo=0
  for j in "${jobs[@]}"; do
    read -r kind _ seed _ <<< "$j"
    [ -e "$w/$arm/$seed/$kind/$kind.safetensors" ] || todo=1
  done
  [ "$todo" = 0 ] && { log "skipped $arm (trained)"; continue; }
  if [ ! -e "$g/math-m811b-$arm-v1-pairs/manifest.json" ]; then
    corpus "$arm" || { log "failed: corpus $arm"; status=1; continue; }
    features "$arm" || { log "failed: features $arm"; status=1; continue; }
  fi
  mkdir -p "$w/corpora/$arm"
  [ -e "$g/math-m811b-$arm-v1/manifest.json" ] && cp "$g/math-m811b-$arm-v1/manifest.json" "$w/corpora/$arm/corpus-manifest.json"
  cp "$g/math-m811b-$arm-v1-pairs/manifest.json" "$w/corpora/$arm/pairs-manifest.json"
  rm -rf "$g/math-m811b-$arm-v1"
  running=()
  arm_status=0
  for j in "${jobs[@]}"; do
    read -r kind _ seed features <<< "$j"
    out=$w/$arm/$seed/$kind
    [ -e "$out/$kind.safetensors" ] && continue
    rm -rf "$out"; mkdir -p "$(dirname "$out")"
    if (( ${#running[@]} >= 2 )); then wait "${running[0]}" || arm_status=1; running=("${running[@]:1}"); fi
    wait_memory
    batch=256; [ "$kind" = pairs ] && batch=1024
    nice -n 19 "$JULIA" -t1,0 --gcthreads=1 --startup-file=no --heap-size-hint=4G --project=ml \
      ml/scripts/stroke_model.jl "$kind" --features "$g/$features" --out "$out" --seed "$seed" \
      --threads 3 --batch-size "$batch" --epochs 40 --patience 6 > "$out.log" 2>&1 &
    running+=("$!")
    echo "julia $! $kind $arm $seed" >> "$top/pids"
    log "started $kind $arm $seed"
    sleep 30
  done
  for p in "${running[@]}"; do wait "$p" || arm_status=1; done
  if [ "$arm_status" = 0 ]; then
    rm -rf "$g/math-m811b-$arm-v1-pairs"
    log "trained $arm"
  else
    status=1
    log "failed: training $arm (features kept for a restart)"
  fi
done
(cd "$w" && find . -type f -print0 | sort -z | xargs -0 sha256sum) > "$top/outputs.sha256"
log "finished status $status"
[ "$status" = 0 ]
