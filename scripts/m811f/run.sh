#!/usr/bin/env bash
# M8.11f remote run (eval/thresholds/m8.11f-latex-prior.toml): download the
# registered base model at its pinned revision, fine-tune it on each formula
# corpus variant, then sample formulas from each fine-tuned model. Started by
# launch.sh with setsid from ~/latex-prior/repo, inside a Nix shell with
# Julia, after ../watch.sh. Writes ../run.pid first, then ../platform.log,
# ../progress.log, ../outputs.sha256 and ../done.
#
# Each Julia process runs under nice -n 19 and taskset with a 4 GB heap hint:
# 10 CPUs and 10 BLAS threads when no VM runs and MemAvailable >= 12 GiB,
# otherwise 4 CPUs and 4 threads (the watcher pauses it above 6 GB). The mode
# is written to ../threads; when the watcher stops a process to change mode,
# the step restarts from its checkpoint. Resumable: a finished model
# (run.json) or sample file is skipped. Only public formula text is staged:
# no ink, nothing private. VARIANTS (default "permissive bysa") picks the
# variants of this host, so two hosts can share the run.
top=$(cd .. && pwd)
rm -f "$top/done"
trap 'touch "$top/done"' EXIT
echo "pgid $(ps -o pgid= $$ | tr -d ' ')" >> "$top/run.pid"
echo "run $$" >> "$top/run.pid"
JULIA=$(julia --startup-file=no -e 'print(joinpath(Sys.BINDIR, "julia"))')
source scripts/m811f/env.sh
set +e
log() { echo "$* $(date -u)" >> "$top/progress.log"; }
gib=$((1024 * 1024))
available() { awk '/MemAvailable/ { print $2 }' /proc/meminfo; }
vms() { ps -eo comm= | grep -c -E '^qemu' || true; }
start_kib=$(available)
log "start MemAvailable $start_kib KiB, VMs $(vms)"
(( start_kib >= 12 * gib )) || { log "MemAvailable below 12 GiB, not starting"; exit 1; }
(cd "$top" && sha256sum --quiet -c inputs.sha256) || { log "input hash mismatch, not starting"; exit 1; }
! find "$top" -path "$top/.julia" -prune -o \( -name '*.inkml' -o -name '*.zip' \) -print -quit | grep -q . ||
  { log "ink or archive staged, not starting"; exit 1; }
{ date -u; cat "$top/COMMIT"; grep -m1 "model name" /proc/cpuinfo; nproc; "$JULIA" --version; } > "$top/platform.log"

# Base model, pinned revision of data/models.toml (smollm2-135m).
REPO=HuggingFaceTB/SmolLM2-135M
REV=93efa2f097d58c2a74874c7e644dbc9b0cee75a2
base=$top/base
mkdir -p "$base"
blob() { (printf 'blob %d\0' "$(stat -c %s "$1")"; cat "$1") | sha1sum | cut -d' ' -f1; }
fetch() { # file expected kind
  local f=$base/$1 got
  if [ ! -s "$f" ]; then
    curl -sSfL --retry 5 -o "$f.part" "https://huggingface.co/$REPO/resolve/$REV/$1" && mv "$f.part" "$f"
  fi
  if [ "$3" = sha256 ]; then got=$(sha256sum "$f" | cut -d' ' -f1); else got=$(blob "$f"); fi
  [ "$got" = "$2" ] || { log "$1: hash $got, expected $2"; rm -f "$f"; exit 1; }
}
fetch model.safetensors 80521b40281d6ce74e35c9282c22539e75aa0ac8578892b2a59955ef78d55da1 sha256
fetch config.json ccf3dac2f33905d152adbdf3886b5e38a4eb7579 blob
fetch tokenizer.json f922b1797f0c88e71addc8393787831f2477a4bd blob
log "base model $REPO@$REV checked"

# One Julia step, restarted from its checkpoint whenever the watcher stops
# it to change the thread mode. Gives up after 3 failures that were not
# such restarts.
step() { # name args...
  local name=$1 failures=0 code n heap
  shift
  while :; do
    # The same 4 GB heap hint in both modes keeps the job under the 6 GB
    # ceiling, so its own memory does not push MemAvailable under 12 GiB.
    heap=4G
    if [ "$(vms)" = 0 ] && (( $(available) >= 12 * gib )); then n=10; else n=4; fi
    echo "$n" > "$top/threads"
    log "$name: $n threads"
    # CPUS (for example 0,2,4,6,8,10,12,14: one thread per physical core)
    # overrides the CPU list; the thread count follows it, at most n.
    cpus=0-$((n - 1))
    if [ -n "${CPUS:-}" ]; then
      cpus=$(echo "$CPUS" | cut -d, -f1-"$n"); n=$(echo "$cpus" | tr , '\n' | wc -l)
    fi
    OPENBLAS_NUM_THREADS=$n taskset -c "$cpus" nice -n 19 "$JULIA" -t1 --gcthreads=1 \
      --startup-file=no --heap-size-hint=$heap --project=ml/test "$@" < /dev/null &
    echo "julia $! $name" >> "$top/run.pid"
    wait $!; code=$?
    [ "$code" = 0 ] && return 0
    if [ "$code" = 143 ]; then log "$name: restarted by the watcher"; continue; fi
    failures=$((failures + 1)); log "$name: exit $code (failure $failures)"
    (( failures < 3 )) || return 1
    sleep 60
  done
}
step setup -e 'using Pkg; Pkg.instantiate(); Pkg.precompile()' >> "$top/setup.log" 2>&1 || { log "setup failed"; exit 1; }
du -sh "$top" >> "$top/platform.log"
SAMPLES=${SAMPLES:-30000}
status=0
for variant in ${VARIANTS:-permissive bysa}; do
  out=models/m8.11f/$variant
  mkdir -p "$out"
  if [ ! -e "$out/run.json" ]; then
    step "train $variant" ml/scripts/latex_lm.jl train --base "$base" --out "$out" \
      --corpus "$top/corpus/$variant.txt" --seed 11 --block 128 --batch 8 --micro-batch 4 --rate 1e-4 \
      --max-tokens 1000000 --checkpoint-minutes 5 >> "$out.log" 2>&1 ||
      { status=1; log "training $variant failed"; continue; }
    log "trained $variant"
  fi
  if [ "$(wc -l < "$out/samples.txt" 2>/dev/null || echo 0)" -lt "$SAMPLES" ]; then
    # A restart may leave a partial chunk: drop it, the chunk is drawn again.
    if [ -s "$out/samples.txt" ]; then
      keep=$(( $(wc -l < "$out/samples.txt") / 64 * 64 ))
      head -n "$keep" "$out/samples.txt" > "$out/samples.tmp" && mv "$out/samples.tmp" "$out/samples.txt"
    fi
    step "sample $variant" ml/scripts/latex_lm.jl sample --base "$base" --model "$out" \
      --out "$out/samples.txt" --count "$SAMPLES" --seed 12 --batch 64 --max-len 96 >> "$out.log" 2>&1 ||
      { status=1; log "sampling $variant failed"; continue; }
    log "sampled $variant"
  fi
  du -sh "$top" >> "$top/progress.log"
done
(cd models/m8.11f && find . -type f ! -name '*.safetensors' -print0 | sort -z | xargs -0 sha256sum) > "$top/outputs.sha256"
log "finished status $status"
[ "$status" = 0 ]
