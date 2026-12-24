#!/usr/bin/env bash
# M2.12 steps (eval/thresholds/m2.12-styles.toml). On the training host,
# launch.sh runs them under the [compute] limits; never start them by hand
# there. Run from the repository root:
#
#   scripts/m212/run.sh OUT STEP [ARGS...]
#
#   limits          check the limits and the staged inputs only
#   build           inkrec, inksynth and the preprocessing library (cargo -j4)
#                   and the Julia environment; versions and hashes to
#                   OUT/platform.log
#   pools           the four inksynth pools of [pools] with their coherence
#                   checks, 4 at a time, into data/generated/m212 (never
#                   copied back); their manifests (no ink) to OUT/pools
#   dry             seed 27, arms C-SA and PR-SA: one update on the 32 longest
#                   samples with 1 and with 2 BLAS threads, one process at a
#                   time; peak RSS to OUT/dry-rss.tsv, the BLAS choice of
#                   [training] to OUT/blas.txt
#   train           the 5 arms x 3 seeds from the start checkpoints,
#                   min(3, 9.0e9 / dry-run peak RSS) processes at a time
#   score lm06      valid-cross (the selection view) and valid-rep (reported)
#                   with lm06 (amendment 1), the school pool valid split and
#                   the synthetic guards of base and the 15 checkpoints, 4
#                   workers, then the selection, OUT/scores/choice.json
#   test CANDIDATE_DIR M211_DIR M29_DIR
#                   the single test reading, on the maintainer's signal only,
#                   from a checkout that holds the PluColl test ink (never
#                   staged on the training host): test-late with the
#                   candidate (lm06), M2.9 (shipped) and the M2.11 candidate
#                   (lm06), the NLUK v1 test with the same (continuity), and
#                   the synthetic test views, into OUT/scores/test*
#
# Every step is resumable (OUT/status), logs to OUT/logs and OUT/progress.log,
# and ends by rewriting OUT/outputs.sha256 over every output file. "base" is
# the M2.9 delayed checkpoint of each seed (models/m212-start/SEED); I-SA
# starts from the M2.11 SA checkpoint (models/m212-start-sa/SEED). Hashes:
# start.tsv.
set -euo pipefail
[ $# -ge 2 ] || { sed -n 2,37p "$0" >&2; exit 2; }
out=$1 step=$2
shift 2
cd "$(dirname "$0")/../.."
mkdir -p "$out"/{logs,status,runs,scores,pools}
out=$(cd "$out" && pwd)
top=$(cd "$out/.." && pwd)
case "$out" in *inkcommons-private*|*/captures*) echo "private path refused: $out" >&2; exit 1 ;; esac
g=data/generated
lm=models/m24c/lm
inkrec=$PWD/target/release/inkrec
inksynth=$PWD/target/release/inksynth
seeds=(7 17 27)
arms=(C-SA P-SA R-SA PR-SA I-SA)
pools=(control population random school)
population=$g/m212/population.json
read_model=models/m29/27/delayed
inputs=("$g/m24c/tablet" "$g/m28/robust" "$g/m29/robust" "$g/m27b/numeric" "$g/m29/numeric"
        "$g/m26b/special" "$g/m29/special" "$g/plucoll" "$g/plucoll-sessions" "$g/m24c/nluk.txt" data/texts.toml
        "$g/m212/control" "$g/m212/population" "$g/m212/random")
note() { echo "$(date -u) $*" | tee -a "$out/progress.log"; }
# launch.sh: this process leads the group the watcher pauses.
[ -e "$top/pids" ] && echo "pgid $(ps -o pgid= $$ | tr -d ' ')" >> "$top/pids"

# Start checkpoint of SEED [ARM] and the first 16 hex digits of its SHA-256.
start_kind() { [ "${2:-}" = I-SA ] && echo m212-start-sa || echo m212-start; }
start_dir() { echo "models/$(start_kind "$@")/$1"; }
start_sha() { awk -v k="$(start_kind "$@")" -v s="$1" '$1 == k && $2 == s { print $3 }' "$top/start.tsv"; }

# Limits seen from inside: the CPUs of M212_CPUS (default 8-15), nice 19 and
# MemoryMax 9.5G without swap on this process's own cgroup.
check_limits() {
  local cpus nice cg
  cpus=$(taskset -pc $$ | sed 's/.*: //')
  nice=$(ps -o ni= -p $$ | tr -d ' ')
  [ "$cpus" = "${M212_CPUS:-8-15}" ] || { echo "CPU affinity $cpus, expected ${M212_CPUS:-8-15}" >&2; exit 1; }
  [ "$nice" = 19 ] || { echo "nice $nice, expected 19" >&2; exit 1; }
  cg=/sys/fs/cgroup$(awk -F: '$1 == "0" { print $3 }' /proc/self/cgroup)
  [ "$(cat "$cg/memory.max" 2>/dev/null)" = 10200547328 ] && [ "$(cat "$cg/memory.swap.max" 2>/dev/null)" = 0 ] ||
    { echo "cgroup $cg: memory.max and memory.swap.max are not 9.5G and 0" >&2; exit 1; }
  echo "$(date -u) $step: cpus $cpus, nice $nice, cgroup $cg" >> "$out/platform.log"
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

# One pool: NAME; kept when finished.
pool() {
  local name=$1 dir=$g/m212/$1 pop=()
  [ -e "$out/status/pool-$name" ] && { note "kept pool $name"; return 0; }
  rm -rf "$dir"
  [ "$name" = population ] || [ "$name" = random ] && pop=(--population "$population")
  "$inksynth" --out "$dir" --config "data/synth/m212/$name.toml" --exclude-nluk-tokens "$g/m24c/nluk.txt" \
    "${pop[@]}" --read-model "$read_model" > "$out/logs/pool-$name.log" 2>&1 ||
    { note "FAILED pool $name (log $out/logs/pool-$name.log)"; return 1; }
  cp "$dir/manifest.json" "$out/pools/$name.json"
  (cd "$dir" && find . -name index.jsonl -print0 | sort -z | xargs -0 sha256sum) > "$out/pools/$name.index.sha256"
  touch "$out/status/pool-$name"
  note "pool $name: $(json_get "$dir/manifest.json" coherence regenerated) drawn again, $(json_get "$dir/manifest.json" coherence fallbacks) fallbacks"
}

# One training unit: SEED ARM NAME [FLAGS...]; skipped when finished.
train() {
  local seed=$1 arm=$2 name=$3
  shift 3
  [ -e "$out/status/$seed-$name" ] && { note "kept $seed $name"; return 0; }
  rm -rf "${out:?}/runs/$seed/$name" "${out:?}/runs/$seed/$name-dry"
  julia -t1,0 --gcthreads=1 --project=ml ml/scripts/m2_12.jl "${inputs[@]}" "$(sha256sum < "$population" | cut -d' ' -f1)" \
    "$(start_dir "$seed" "$arm")" "$(start_sha "$seed" "$arm")" "$out/runs" "$seed" "$arm" "$@" \
    > "$out/logs/$seed-$name.log" 2>&1 ||
    { note "FAILED $seed $name (log $out/logs/$seed-$name.log)"; return 1; }
  local result=$out/runs/$seed/$arm/model.safetensors
  if [[ " $* " == *" --dry-run "* ]]; then
    mkdir -p "$out/runs/$seed/dry"
    mv "$out/runs/$seed/$arm-dry/dry.json" "$out/runs/$seed/dry/$name.json"
    rmdir "$out/runs/$seed/$arm-dry"
    result=$out/runs/$seed/dry/$name.json
  fi
  sha256sum "$result" > "$out/status/$seed-$name"
  note "trained $seed $name"
}

flags() { # [decoder] decodings of the M2.11 [decoding] arms
  local w=0.35 tta=""
  case "$1" in plain|lm06|tta|tta_lm06) ;; *) echo "unknown decoding $1" >&2; return 1 ;; esac
  [[ $1 == *lm06 ]] && w=0.6
  [[ $1 == tta* ]] && tta="--tta default"
  echo "--mark-order strokes --beam 4 --lm $lm 4 $w 1.5 1.0 $tta"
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

json_get() { # FILE KEY... -> the value at that path
  julia --startup-file=no --project=ml -e 'import JSON; let v = JSON.parsefile(ARGS[1]); for k in ARGS[2:end]; v = v[k]; end; print(v); end' "$@"
}

# Concurrent training processes: min(3, 9.0e9 / the largest dry-run peak RSS), at least 1.
concurrency() {
  local peak n
  [ -s "$out/dry-rss.tsv" ] || { echo "run the dry step first" >&2; return 1; }
  peak=$(awk '$3 > m { m = $3 } END { print m + 0 }' "$out/dry-rss.tsv")
  (( peak > 0 )) || { echo "no dry-run RSS" >&2; return 1; }
  n=$(( 9000000000 / peak ))
  (( n > 3 )) && n=3
  (( n < 1 )) && n=1
  echo "$n"
}

case "$step" in
  limits)
    check_limits
    check_inputs
    { date -u; grep -m1 'model name' /proc/cpuinfo; free -b | head -2; cat "$top/start.tsv"; } >> "$out/platform.log"
    ;;
  build)
    check_limits
    check_inputs
    { date -u; git rev-parse HEAD; grep -m1 'model name' /proc/cpuinfo; free -b | head -2
      julia --version; rustc -V; cargo -V; } >> "$out/platform.log"
    cargo build --quiet --locked --release -j4 -p inkcommons-eval -p inkcommons-preprocess-ffi -p inkcommons-synth
    julia -t1,0 --project=ml -e 'using Pkg; Pkg.instantiate(); Pkg.precompile()'
    sha256sum ml/Manifest.toml target/release/inkrec target/release/inksynth \
      target/release/libinkcommons_preprocess_ffi.so "$population" >> "$out/platform.log"
    ;;
  pools)
    check_limits
    check_inputs
    for p in "${pools[@]}"; do echo "pool $p"; done | run_jobs 4 0
    ;;
  dry)
    check_limits
    check_inputs
    for arm in C-SA PR-SA; do
      for b in 1 2; do echo "train 27 $arm $arm-blas$b --dry-run --blas $b"; done
    done | run_jobs 1 0
    for arm in C-SA PR-SA; do
      for b in 1 2; do
        f=$out/runs/27/dry/$arm-blas$b.json
        printf '%s\t%s\t%s\t%s\n' "$arm" "$b" "$(json_get "$f" max_rss_bytes)" "$(json_get "$f" seconds)"
      done
    done > "$out/dry-rss.tsv"
    awk -F'\t' 'NF != 4 || $3 !~ /^[0-9]+$/ || $4 !~ /^[0-9.e+-]+$/ { bad = 1 } END { exit bad }' "$out/dry-rss.tsv" ||
      { echo "incomplete dry-run record: $out/dry-rss.tsv" >&2; exit 1; }
    # [training]: 2 BLAS threads if both arms update at least 1.25x faster with them.
    awk '{ s[$1, $2] = $4 } END { ok = 1; for (a in s) { split(a, k, SUBSEP); if (k[2] == 1 && s[k[1], 1] < 1.25 * s[k[1], 2]) ok = 0 } print ok ? 2 : 1 }' \
      "$out/dry-rss.tsv" > "$out/blas.txt"
    note "dry run (arm, BLAS threads, peak RSS bytes, seconds): $(tr '\n' ' ' < "$out/dry-rss.tsv"); BLAS threads $(cat "$out/blas.txt")"
    ;;
  train)
    check_limits
    check_inputs
    [ -s "$out/blas.txt" ] || { echo "run the dry step first" >&2; exit 1; }
    blas=$(cat "$out/blas.txt")
    for seed in "${seeds[@]}"; do
      for arm in "${arms[@]}"; do echo "train $seed $arm $arm --blas $blas"; done
    done | run_jobs "$(concurrency)" 30
    ;;
  score)
    [ $# = 1 ] && [ "$1" = lm06 ] || { echo "score lm06 (amendment 1 [decoder])" >&2; exit 2; }
    check_limits
    check_inputs
    [ -e "$out/status/scores" ] || {
      dir=$out/scores
      mkdir -p "$dir/dev" "$dir/rep"
      echo "$1" > "$dir/decoding.txt"
      writers "$g/plucoll-m212/valid/en/index.jsonl" > "$dir/dev/writers.tsv"
      writers "$g/plucoll-sessions/valid/en/index.jsonl" > "$dir/rep/writers.tsv"
      pairs=()
      for seed in "${seeds[@]}"; do
        pairs+=("base/$seed=$(start_dir "$seed")/model.safetensors")
        for arm in "${arms[@]}"; do pairs+=("$arm/$seed=$out/runs/$seed/$arm/model.safetensors"); done
      done
      for p in "${pairs[@]}"; do
        echo "batch ${p#*=} $g/plucoll-m212 valid $dir/dev/${p%%=*} $1"
        echo "batch ${p#*=} $g/plucoll-sessions valid $dir/rep/${p%%=*} $1"
        echo "batch ${p#*=} $g/m212/school valid $dir/school/${p%%=*} plain"
      done | run_jobs 4 0
      rm -rf "$dir/guards"
      scripts/m29-score.sh valid "$dir/guards" 4 "$lm" "$g/m24c/tablet" "$g/m26b/special" "$g/plucoll" \
        "$g/m28/numeric-eval" "$g/m28" "$g/m29" "${pairs[@]}" > "$out/logs/guards.log" 2>&1
      touch "$out/status/scores"
      note "scored"
    }
    julia -t1,0 --project=ml ml/scripts/m2_12_select.jl select "$out/scores" "$out/scores/choice.json" \
      --runs "$out/runs" | tee -a "$out/progress.log"
    ;;
  test)
    [ $# = 3 ] || { echo "test CANDIDATE_DIR M211_DIR M29_DIR" >&2; exit 2; }
    for c in plucoll-m212 plucoll; do
      [ -n "$(find "$g/$c/test" -name '*.inkml' -print -quit)" ] ||
        { echo "no $c test ink here: read the test on the maintainer's signal, from a checkout that holds it" >&2; exit 1; }
    done
    [ -e "$out/scores/test-late" ] && { echo "the test was already read: $out/scores/test-late" >&2; exit 1; }
    # Amendment 1: test-late index as pre-registered.
    sha256sum "$g/plucoll-m212/test/en/index.jsonl" | grep -q '^811a6aeb12c21bac' ||
      { echo "$g/plucoll-m212/test/en is not the rule's test-late view" >&2; exit 1; }
    # The school pool, generated again here: the same commit and seed give
    # the same pool, checked against the training host's index hashes.
    [ -e "$g/m212/school" ] || "$inksynth" --out "$g/m212/school" --config data/synth/m212/school.toml \
      --exclude-nluk-tokens "$g/m24c/nluk.txt" --read-model "$read_model" > "$out/logs/pool-school-local.log" 2>&1
    (cd "$g/m212/school" && sha256sum --quiet -c "$out/pools/school.index.sha256") ||
      { echo "the local school pool differs from the training host's" >&2; exit 1; }
    dir=$out/scores
    mkdir -p "$dir/test-late" "$dir/test"
    writers "$g/plucoll-m212/test/en/index.jsonl" > "$dir/test-late/writers.tsv"
    # id<TAB>session from the manifest's session blocks.
    julia --startup-file=no --project=ml -e 'import JSON
      for b in JSON.parsefile(ARGS[1])["sources"][1]["protocol"]["session_blocks"]["test"], i in 0:b["words"]-1
        println(b["first_id"] + i, "\t", b["session"])
      end' "$g/plucoll-m212/manifest.json" > "$dir/test-late/sessions.tsv"
    [ "$(cut -f1 "$dir/test-late/sessions.tsv" | sort)" = "$(cut -f1 "$dir/test-late/writers.tsv" | sort)" ] ||
      { echo "session blocks do not cover the test-late words" >&2; exit 1; }
    writers "$g/plucoll/test/en/index.jsonl" > "$dir/test/writers-en.tsv"
    writers "$g/plucoll/test/nl/index.jsonl" > "$dir/test/writers-nl.tsv"
    {
      echo "batch $1/model.safetensors $g/plucoll-m212 test $dir/test-late/candidate lm06"
      echo "batch $3/model.safetensors $g/plucoll-m212 test $dir/test-late/m2.9 plain"
      echo "batch $2/model.safetensors $g/plucoll-m212 test $dir/test-late/m2.11 lm06"
      echo "batch $1/model.safetensors $g/plucoll test $dir/test/candidate lm06"
      echo "batch $3/model.safetensors $g/plucoll test $dir/test/m2.9 plain"
      echo "batch $2/model.safetensors $g/plucoll test $dir/test/m2.11 lm06"
      echo "batch $1/model.safetensors $g/m212/school test $dir/test-school/candidate plain"
      echo "batch $3/model.safetensors $g/m212/school test $dir/test-school/m2.9 plain"
    } | run_jobs 3 0
    scripts/m29-score.sh test "$dir/test-guards" 3 "$lm" "$g/m24c/tablet" "$g/m26b/special" "$g/plucoll" \
      "$g/m28/numeric-eval" "$g/m28" "$g/m29" "m2.9/test=$3/model.safetensors" "m2.11/test=$2/model.safetensors" \
      "candidate/test=$1/model.safetensors" > "$out/logs/guards-test.log" 2>&1
    sha256sum "$1/model.safetensors" "$2/model.safetensors" "$3/model.safetensors" > "$dir/test-models.sha256"
    note "test read; run ml/scripts/m2_12_select.jl test $dir OUT.json --budget BUDGET.json"
    ;;
  *) echo "unknown step $step" >&2; exit 2 ;;
esac
seal
