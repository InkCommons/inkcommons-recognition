#!/usr/bin/env bash
# M2.11 steps (eval/thresholds/m2.11-plucoll.toml). On the training host,
# launch.sh runs them under the [compute] limits; never start them by hand
# there. Run from the repository root:
#
#   scripts/m211/run.sh OUT STEP [ARGS...]
#
#   limits                check the limits and the staged inputs only
#   build                 inkrec and the preprocessing library (cargo -j4)
#                         and the Julia environment; versions and hashes to
#                         OUT/platform.log
#   dry                   seed 27: one update of each phase 1 arm and of
#                         W128 on the 32 longest samples (peak RSS, sample
#                         ids, shares), one process at a time
#   phase1                arms C, S, A, SA x seeds 7, 17, 27 from the M2.9
#                         delayed checkpoints, min(3, 5.5 GB / dry-run peak
#                         RSS) processes at a time (also in phase 2)
#   score1                dev (PluColl sessions valid) and synthetic guards
#                         of base and the 12 checkpoints, then the phase 1
#                         choice, OUT/scores/phase1/choice.json
#   phase2                W64 and W128 from the phase 1 winner of each seed:
#                         the W64 units, then the W128 units
#   score2                dev and guards of base, W64 and W128 (the phase 2
#                         choice also needs the browser budget: README.md)
#   decoding LABEL SEED   the four [decoding] arms of OUT/runs/SEED/LABEL on
#                         the dev, into OUT/scores/phase2/decoding
#   test CANDIDATE_DIR DECODING M29_DIR M28_DIR M210_DIR
#                         the single test reading, on the maintainer's
#                         signal only, from a checkout that holds the
#                         PluColl test ink (never staged on the training
#                         host), into OUT/scores/test
#
# Every step is resumable (OUT/status), logs to OUT/logs and OUT/progress.log,
# and ends by rewriting OUT/outputs.sha256 over every output file. Scoring
# runs M211_JOBS inkrec workers (default 3). Base is
# the M2.9 delayed checkpoint of each seed (models/m29/SEED/delayed).
set -euo pipefail
[ $# -ge 2 ] || { sed -n 2,33p "$0" >&2; exit 2; }
out=$1 step=$2
shift 2
cd "$(dirname "$0")/../.."
mkdir -p "$out"/{logs,status,runs,scores}
out=$(cd "$out" && pwd)
top=$(cd "$out/.." && pwd)
case "$out" in *inkcommons-private*|*/captures*) echo "private path refused: $out" >&2; exit 1 ;; esac
g=data/generated
lm=models/m24c/lm
inkrec=$PWD/target/release/inkrec
seeds=(7 17 27)
# Scoring workers (inkrec), 3 unless M211_JOBS says otherwise.
workers=${M211_JOBS:-3}
[[ $workers =~ ^[1-9][0-9]*$ ]] || { echo "M211_JOBS is a positive integer" >&2; exit 2; }
inputs=("$g/m24c/tablet" "$g/m28/robust" "$g/m29/robust" "$g/m27b/numeric" "$g/m29/numeric"
        "$g/m26b/special" "$g/m29/special" "$g/plucoll" "$g/plucoll-sessions" "$g/m24c/nluk.txt" data/texts.toml)
note() { echo "$(date -u) $*" | tee -a "$out/progress.log"; }
# launch.sh: this process leads the group the watcher pauses.
[ -e "$top/pids" ] && echo "pgid $(ps -o pgid= $$ | tr -d ' ')" >> "$top/pids"

# Limits seen from inside: the CPUs of M211_CPUS (default 0-3), nice 19 and, with the cgroup cap,
# MemoryMax 6G and no swap on this process's own cgroup.
check_limits() {
  local cpus nice cg
  cpus=$(taskset -pc $$ | sed 's/.*: //')
  nice=$(ps -o ni= -p $$ | tr -d ' ')
  [ "$cpus" = "${M211_CPUS:-0-3}" ] || { echo "CPU affinity $cpus, expected ${M211_CPUS:-0-3}" >&2; exit 1; }
  [ "$nice" = 19 ] || { echo "nice $nice, expected 19" >&2; exit 1; }
  if [ "${M211_CAP:-cgroup}" = cgroup ]; then
    cg=/sys/fs/cgroup$(awk -F: '$1 == "0" { print $3 }' /proc/self/cgroup)
    [ "$(cat "$cg/memory.max" 2>/dev/null)" = 6442450944 ] && [ "$(cat "$cg/memory.swap.max" 2>/dev/null)" = 0 ] ||
      { echo "cgroup $cg: memory.max and memory.swap.max are not 6G and 0" >&2; exit 1; }
  else
    [ "$(ulimit -v)" = $((6 * 1024 * 1024)) ] || { echo "ulimit -v $(ulimit -v), expected 6 GiB" >&2; exit 1; }
  fi
  echo "$(date -u) $step: cpus $cpus, nice $nice, cap ${M211_CAP:-cgroup}" >> "$out/platform.log"
}

# No ink but data/generated and the committed synthetic fixtures; staged
# inputs unchanged and none private.
check_inputs() {
  local unexpected
  unexpected=$(comm -23 <(find . \( -path ./data/generated -o -path ./.julia -o -path ./target \) -prune -o -name '*.inkml' -print | sed 's|^./||' | sort) \
    <(git ls-files '*.inkml' | sort) | head -1)
  [ -z "$unexpected" ] || { echo "unexpected ink outside data/generated: $unexpected" >&2; exit 1; }
  if [ -f "$top/inputs.sha256" ]; then
    (cd "$top" && sha256sum --quiet -c inputs.sha256)
    ! grep -q -e inkcommons-private -e /captures/ "$top/inputs.sha256" || { echo "private input listed" >&2; exit 1; }
  fi
}

# The last log line is written first, so every listed file is final.
seal() {
  note "$step done: $(cd "$out" && find . -type f ! -name outputs.sha256 | wc -l) files in outputs.sha256"
  (cd "$out" && find . -type f ! -name outputs.sha256 -print0 | sort -z | xargs -0 sha256sum) > "$out/outputs.sha256"
}

wait_memory() { while (( $(awk '/MemAvailable/ { print $2 }' /proc/meminfo) < 8 * 1024 * 1024 )); do sleep 15; done; }

# Function calls on stdin, one per line, at most $1 at a time, $2 seconds
# apart; fails if any call failed.
run_jobs() {
  local max=$1 delay=$2 status=0 line
  local -a lines
  mapfile -t lines
  for line in "${lines[@]}"; do
    while (( $(jobs -rp | wc -l) >= max )); do wait -n || status=1; done
    (( delay > 0 )) && wait_memory
    # shellcheck disable=SC2086
    $line &
    sleep "$delay"
  done
  while (( $(jobs -rp | wc -l) > 0 )); do wait -n || status=1; done
  return "$status"
}

# One training unit: SEED ARM START NAME [FLAGS...]; skipped when finished.
train() {
  local seed=$1 arm=$2 start=$3 name=$4
  shift 4
  [ -e "$out/status/$seed-$name" ] && { note "kept $seed $name"; return 0; }
  rm -rf "${out:?}/runs/$seed/$name"
  julia -t1,0 --gcthreads=1 --project=ml ml/scripts/m2_11.jl "${inputs[@]}" "$start" "$out/runs" "$seed" "$arm" \
    --name "$name" "$@" > "$out/logs/$seed-$name.log" 2>&1 ||
    { note "FAILED $seed $name (log $out/logs/$seed-$name.log)"; return 1; }
  local result=$out/runs/$seed/$name/model.safetensors
  [[ " $* " == *" --dry-run "* ]] && result=$out/runs/$seed/$name/dry.json
  sha256sum "$result" > "$out/status/$seed-$name"
  note "trained $seed $name"
}

flags() { # decoding arm of [decoding]: plain, lm06, tta, tta_lm06
  local w=0.35 tta=""
  case "$1" in plain|lm06|tta|tta_lm06) ;; *) echo "unknown decoding $1" >&2; return 1 ;; esac
  [[ $1 == *lm06 ]] && w=0.6
  [[ $1 == tta* ]] && tta="--tta default"
  # inkrec batch reads --tta before --beam and --lm.
  echo "--mark-order strokes $tta --beam 4 --lm $lm 4 $w 1.5 1.0"
}

# One reading: MODEL CORPUS SPLIT DIR DECODING; kept when finished.
batch() {
  [ -e "$4/run.json" ] && return 0
  rm -rf "$4"
  mkdir -p "$(dirname "$4")"
  # shellcheck disable=SC2046
  "$inkrec" batch "$1" "$2" "$3" "$4" $(flags "$5") > /dev/null 2>> "$out/logs/batch.log" ||
    { note "FAILED reading $4"; return 1; }
}

writers() { # index.jsonl -> id<TAB>hand (public PluColl writer hashes)
  julia --startup-file=no --project=ml -e 'import JSON; for l in eachline(ARGS[1]); r = JSON.parse(l); println(r["id"], "\t", r["hand"]); end' "$1"
}

# Dev and guards of base and LABEL... for every seed, into OUT/scores/PHASE.
score() {
  local phase=$1 dir=$out/scores/$1 label seed
  shift
  [ -e "$out/status/scores-$phase" ] && { note "kept scores-$phase"; return 0; }
  local -a pairs=()
  for seed in "${seeds[@]}"; do
    pairs+=("base/$seed=models/m29/$seed/delayed/model.safetensors")
    for label in "$@"; do pairs+=("$label/$seed=$out/runs/$seed/$label/model.safetensors"); done
  done
  mkdir -p "$dir/dev"
  writers "$g/plucoll-sessions/valid/en/index.jsonl" > "$dir/dev/writers.tsv"
  for p in "${pairs[@]}"; do
    echo "batch ${p#*=} $g/plucoll-sessions valid $dir/dev/${p%%=*} plain"
  done | run_jobs "$workers" 0
  rm -rf "$dir/guards"
  scripts/m29-score.sh valid "$dir/guards" "$workers" "$lm" "$g/m24c/tablet" "$g/m26b/special" "$g/plucoll" \
    "$g/m28/numeric-eval" "$g/m28" "$g/m29" "${pairs[@]}" > "$out/logs/guards-$phase.log" 2>&1
  touch "$out/status/scores-$phase"
  note "scored $phase"
}

select_rule() { # MODE SCORES OUT.json [OPTIONS]
  julia -t1,0 --project=ml ml/scripts/m2_11_select.jl "$@" | tee -a "$out/progress.log"
}

# Concurrent training processes for the arms named: min(3, 5.5 GB / the
# largest peak RSS the dry run measured for them), at least 1.
concurrency() {
  local peak
  [ -s "$out/dry-rss.tsv" ] || { echo "run the dry step first" >&2; return 1; }
  peak=$(awk -v want=" $* " 'index(want, " " $1 " ") && $2 > m { m = $2 } END { print m + 0 }' "$out/dry-rss.tsv")
  (( peak > 0 )) || { echo "no dry-run RSS for $*" >&2; return 1; }
  local n=$(( 5500000000 / peak ))
  (( n > 3 )) && n=3
  (( n < 1 )) && n=1
  echo "$n"
}

json_field() { julia --startup-file=no --project=ml -e 'import JSON; print(JSON.parsefile(ARGS[1])[ARGS[2]])' "$1" "$2"; }

case "$step" in
  limits)
    check_limits
    check_inputs
    { date -u; grep -m1 'model name' /proc/cpuinfo; nproc; free -b | head -2; } >> "$out/platform.log"
    ;;
  build)
    check_limits
    check_inputs
    { date -u; git rev-parse HEAD; grep -m1 'model name' /proc/cpuinfo; nproc; free -b | head -2
      julia --version; rustc -V; cargo -V; } >> "$out/platform.log"
    cargo build --quiet --locked --release -j4 -p inkcommons-eval -p inkcommons-preprocess-ffi
    julia -t1,0 --project=ml -e 'using Pkg; Pkg.instantiate(); Pkg.precompile()'
    sha256sum ml/Manifest.toml target/release/inkrec target/release/libinkcommons_preprocess_ffi.so >> "$out/platform.log"
    ;;
  dry)
    check_limits
    check_inputs
    for arm in C S A SA; do
      echo "train 27 $arm models/m29/27/delayed dry-$arm --dry-run"
    done | run_jobs 1 0
    # Phase 2 shape: widened, epochs 7-12 (its start-hash check is phase 1 only).
    echo "train 27 C models/m29/27/delayed dry-W128 --widen 128 --epoch-offset 6 --dry-run" | run_jobs 1 0
    for arm in C S A SA W128; do
      printf '%s\t%s\n' "$arm" "$(json_field "$out/runs/27/dry-$arm/dry.json" max_rss_bytes)"
    done > "$out/dry-rss.tsv"
    note "dry run peak RSS (bytes): $(tr '\n' ' ' < "$out/dry-rss.tsv")"
    ;;
  phase1)
    check_limits
    check_inputs
    for seed in "${seeds[@]}"; do
      for arm in C S A SA; do echo "train $seed $arm models/m29/$seed/delayed $arm"; done
    done | run_jobs "$(concurrency C S A SA)" 30
    ;;
  score1)
    check_limits
    check_inputs
    score phase1 C S A SA
    select_rule phase1 "$out/scores/phase1" "$out/scores/phase1/choice.json"
    ;;
  phase2)
    check_limits
    check_inputs
    w1=$(json_field "$out/scores/phase1/choice.json" winner)
    [[ " C S A SA " == *" $w1 "* ]] || { echo "unexpected phase 1 winner $w1" >&2; exit 1; }
    note "phase 2 from $w1"
    for seed in "${seeds[@]}"; do
      echo "train $seed $w1 $out/runs/$seed/$w1 W64 --epoch-offset 6"
    done | run_jobs "$(concurrency "$w1")" 30
    wide=$(concurrency W128)
    for seed in "${seeds[@]}"; do
      echo "train $seed $w1 $out/runs/$seed/$w1 W128 --epoch-offset 6 --widen 128"
    done | run_jobs "$wide" 30
    ;;
  score2)
    check_limits
    check_inputs
    score phase2 W64 W128
    ;;
  decoding)
    [ $# = 2 ] || { echo "decoding LABEL SEED" >&2; exit 2; }
    check_limits
    check_inputs
    model=$out/runs/$2/$1/model.safetensors
    [ -f "$model" ] || { echo "no model $model" >&2; exit 1; }
    echo "$1 $2 $(sha256sum < "$model" | cut -d' ' -f1)" > "$out/scores/phase2/decoding.txt"
    for arm in plain lm06 tta tta_lm06; do
      echo "batch $model $g/plucoll-sessions valid $out/scores/phase2/decoding/$arm $arm"
    done | run_jobs "$workers" 0
    ;;
  test)
    [ $# = 5 ] || { echo "test CANDIDATE_DIR DECODING M29_DIR M28_DIR M210_DIR" >&2; exit 2; }
    [ -n "$(find "$g/plucoll/test" -name '*.inkml' -print -quit)" ] ||
      { echo "no PluColl test ink here: read the test on the maintainer's signal, from a checkout that holds it" >&2; exit 1; }
    [ -e "$out/scores/test" ] && { echo "the test was already read: $out/scores/test" >&2; exit 1; }
    flags "$2" > /dev/null
    dir=$out/scores/test
    mkdir -p "$dir/test"
    writers "$g/plucoll/test/en/index.jsonl" > "$dir/test/writers-en.tsv"
    writers "$g/plucoll/test/nl/index.jsonl" > "$dir/test/writers-nl.tsv"
    {
      echo "batch $1/model.safetensors $g/plucoll test $dir/test/candidate $2"
      echo "batch $1/model.safetensors $g/plucoll test $dir/test/candidate-shipped plain"
      echo "batch $3/model.safetensors $g/plucoll test $dir/test/m2.9 plain"
      echo "batch $4/model.safetensors $g/plucoll test $dir/test/m2.8 plain"
      echo "batch $5/model.safetensors $g/plucoll test $dir/test/m2.10 plain"
    } | run_jobs "$workers" 0
    scripts/m29-score.sh test "$dir/test-guards" "$workers" "$lm" "$g/m24c/tablet" "$g/m26b/special" "$g/plucoll" \
      "$g/m28/numeric-eval" "$g/m28" "$g/m29" "m2.9/test=$3/model.safetensors" "candidate/test=$1/model.safetensors" \
      > "$out/logs/guards-test.log" 2>&1
    sha256sum "$1/model.safetensors" "$3/model.safetensors" "$4/model.safetensors" "$5/model.safetensors" > "$dir/models.sha256"
    note "test read with $2; run ml/scripts/m2_11_select.jl test $dir OUT.json --budget BUDGET.json"
    ;;
  *) echo "unknown step $step" >&2; exit 2 ;;
esac
seal
