#!/usr/bin/env bash
# M2.14 steps (eval/thresholds/m2.14-lines.toml). Run from the repository root:
#
#   scripts/m214/run.sh OUT STEP [ARGS...]
#
# On the training host, launch.sh runs these steps under the [compute]
# limits; never start them by hand there. Public and synthetic data only:
#   limits          check the limits, the staged inputs and the read
#                   checkpoints only
#   build           inkrec, inksynth and the preprocessing library (cargo -j4)
#                   and the Julia environment; versions and hashes to
#                   OUT/platform.log
#   pools           the M2.12 control and school pools and the [special] pool
#                   (data/synth/m214/special.toml), with their coherence
#                   checks, into data/generated/m214 (never copied back); their
#                   manifests and index hashes to OUT/pools
#   dry             seed 27, arms S2c and S2: one update on the 32 longest
#                   samples with 1 and with 2 BLAS threads, one process at a
#                   time; peak RSS to OUT/dry-rss.tsv, the BLAS choice to
#                   OUT/blas.txt; the cost of one plain and one TTA-3 reading
#                   of the synthetic tablet valid split to OUT/dry-read.tsv
#   train           S2c and S2 x 3 seeds from I-SA, concurrency() at a time
#   guards          the synthetic guards (scripts/m213/guards.sh valid) and
#                   the school pool's valid split of base, S0, S2c, S2 and I,
#                   with [decoder], 4 workers
# On the maintainer's machine, from a checkout holding the PluColl views
# (never staged on the training host), with the host's OUT copied back:
#   dev             valid-new, valid-cross, valid-rep and NLUK v1 valid
#                   session 1 of base and every arm, with [decoder],
#                   M214_JOBS workers (default 2), then the selection,
#                   OUT/scores/choice.json
#   test CANDIDATE_DIR M212_DIR M213_DIR M29_DIR
#                   the single test reading, on the maintainer's signal only:
#                   test-cross, NLUK v1 test (en, nl) and test-late with the
#                   candidate, M2.9, the M2.12 and M2.13 candidates ([decoder])
#                   and M2.9 with the shipped decoder; the synthetic test
#                   views; then it adds the readings to
#                   eval/readings/plucoll.tsv. The idle latency
#                   (scripts/m213/budget.sh) comes after it, as the last step.
#
# Every step is resumable (OUT/status), logs to OUT/logs and OUT/progress.log,
# and ends by rewriting OUT/outputs.sha256 over every output file. Read
# checkpoints, checked against [start] (start.tsv): "base" is the M2.9 delayed
# checkpoint of each seed (models/m214-base/SEED), S0 the M2.12 I-SA
# checkpoint (models/m214-isa/SEED, also the start of S2c and S2), I the
# M2.13 arm I (models/m214-i/SEED).
set -euo pipefail
[ $# -ge 2 ] || { sed -n 2,45p "$0" >&2; exit 2; }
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
rule=eval/thresholds/m2.14-lines.toml
seeds=(7 17 27)
trained=(S2c S2)
arms=(S0 S2c S2 I)
read_model=models/m29/27/delayed
special=$g/m214/special
decoder=$(sed -n 's/^flags = "\(.*\)"$/\1/p' "$rule" | head -1)
shipped=$(sed -n 's/^shipped = "\(.*\)"$/\1/p' "$rule" | head -1)
[ "$decoder" = "--mark-order strokes --tta 3 --beam 4 --lm $lm 4 0.6 1.5 1.0" ] ||
  { echo "unexpected [decoder] flags in $rule: $decoder" >&2; exit 1; }
inputs=("$g/m24c/tablet" "$g/m28/robust" "$g/m29/robust" "$g/m27b/numeric" "$g/m29/numeric"
        "$g/m26b/special" "$g/m29/special" "$g/plucoll" "$g/plucoll-sessions" "$g/m24c/nluk.txt" data/texts.toml)
note() { echo "$(date -u) $*" | tee -a "$out/progress.log"; }
[ -e "$top/pids" ] && echo "pgid $(ps -o pgid= $$ | tr -d ' ')" >> "$top/pids"

# Read checkpoints: KIND (base, isa, i) SEED.
kind_dir() { echo "models/m214-$1/$2"; }
start_sha() { awk -v k="$1" -v s="$2" '$1 == k && $2 == s { print $3 }' "$top/start.tsv"; }
# The checkpoint of LABEL and SEED.
model_of() {
  case $1 in
    base) echo "$(kind_dir base "$2")/model.safetensors" ;;
    S0) echo "$(kind_dir isa "$2")/model.safetensors" ;;
    I) echo "$(kind_dir i "$2")/model.safetensors" ;;
    S2c|S2) echo "$out/runs/$2/$1/model.safetensors" ;;
    *) echo "unknown label $1" >&2; return 1 ;;
  esac
}

# Limits seen from inside: the CPUs of M214_CPUS (default 8-15), nice 19 and
# the step scope's MemoryMax (M214_MEMORY) without swap.
check_limits() {
  local cpus nice cg want
  cpus=$(taskset -pc $$ | sed 's/.*: //')
  nice=$(ps -o ni= -p $$ | tr -d ' ')
  want=$(numfmt --from=iec "${M214_MEMORY:?launch.sh sets M214_MEMORY}")
  [ "$cpus" = "${M214_CPUS:-8-15}" ] || { echo "CPU affinity $cpus, expected ${M214_CPUS:-8-15}" >&2; exit 1; }
  [ "$nice" = 19 ] || { echo "nice $nice, expected 19" >&2; exit 1; }
  cg=/sys/fs/cgroup$(awk -F: '$1 == "0" { print $3 }' /proc/self/cgroup)
  [ "$(cat "$cg/memory.max" 2>/dev/null)" = "$want" ] && [ "$(cat "$cg/memory.swap.max" 2>/dev/null)" = 0 ] ||
    { echo "cgroup $cg: memory.max and memory.swap.max are not $M214_MEMORY and 0" >&2; exit 1; }
  echo "$(date -u) $step: cpus $cpus, nice $nice, memory.max $want, cgroup $cg" >> "$out/platform.log"
}

# Host steps: no PluColl validation or test ink, no ink but data/generated
# and the committed synthetic fixtures, staged inputs unchanged and none
# private, and the read checkpoints those of [start].
check_inputs() {
  local unexpected c
  for c in plucoll plucoll-sessions plucoll-m212 plucoll-m213; do
    for s in valid test; do
      [ -z "$(find "$g/$c/$s" -name '*.inkml' -print -quit 2>/dev/null)" ] ||
        { echo "PluColl $s ink in $g/$c: it never goes to the training host" >&2; exit 1; }
    done
  done
  unexpected=$(comm -23 <(find . \( -path ./data/generated -o -path ./.julia -o -path ./target \) -prune -o -name '*.inkml' -print | sed 's|^./||' | sort) \
    <(git ls-files '*.inkml' | sort) | head -1)
  [ -z "$unexpected" ] || { echo "unexpected ink outside data/generated: $unexpected" >&2; exit 1; }
  if [ -f "$top/inputs.sha256" ]; then
    (cd "$top" && sha256sum --quiet -c inputs.sha256)
    ! grep -q -e inkcommons-private -e /captures/ "$top/inputs.sha256" || { echo "private input listed" >&2; exit 1; }
  fi
  check_starts
}

# Every read checkpoint against [start] of the rule.
check_starts() {
  local kind seed key prefix
  for kind in base isa i; do
    key=m29_sha256_prefix
    [ $kind = isa ] && key=isa_sha256_prefix
    [ $kind = i ] && key=m213_i_sha256_prefix
    for seed in "${seeds[@]}"; do
      prefix=$(sha256sum "$(kind_dir $kind "$seed")/model.safetensors" | cut -c1-16)
      grep -q "^$key = .*\b$seed = \"$prefix\"" "$rule" ||
        { echo "$(kind_dir $kind "$seed") ($prefix) is not the rule's $kind checkpoint of seed $seed" >&2; exit 1; }
    done
  done
}

# Local steps: the PluColl views of the rule, with their pinned indexes.
check_views() {
  local f want
  while read -r f want; do
    [ -f "$f" ] && sha256sum "$f" | grep -q "^$want" || { echo "$f is not the rule's view ($want)" >&2; exit 1; }
  done <<VIEWS
$g/plucoll-m213/valid/en/index.jsonl 6c85f15757c57914
$g/plucoll-m212/valid/en/index.jsonl ae6996effcc44ae7
$g/plucoll-sessions/valid/en/index.jsonl 55c0dc36
VIEWS
}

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

json_get() { # FILE KEY... -> the value at that path
  julia --startup-file=no --project=ml -e 'import JSON; let v = JSON.parsefile(ARGS[1]); for k in ARGS[2:end]; v = v[k]; end; print(v); end' "$@"
}

writers() { # index.jsonl -> id<TAB>hand (public PluColl writer hashes)
  julia --startup-file=no --project=ml -e 'import JSON; for l in eachline(ARGS[1]); r = JSON.parse(l); println(r["id"], "\t", r["hand"]); end' "$1"
}

# One inksynth pool: NAME CONFIG DIR [FLAGS...]; kept when finished.
pool() {
  local name=$1 config=$2 dir=$3
  shift 3
  [ -e "$out/status/pool-$name" ] && { note "kept pool $name"; return 0; }
  rm -rf "$dir"
  "$inksynth" --out "$dir" --config "$config" --exclude-nluk-tokens "$g/m24c/nluk.txt" \
    --read-model "$read_model" "$@" > "$out/logs/pool-$name.log" 2>&1 ||
    { note "FAILED pool $name (log $out/logs/pool-$name.log)"; return 1; }
  cp "$dir/manifest.json" "$out/pools/$name.json"
  (cd "$dir" && find . -name index.jsonl -print0 | sort -z | xargs -0 sha256sum) > "$out/pools/$name.index.sha256"
  touch "$out/status/pool-$name"
  note "pool $name: $(json_get "$dir/manifest.json" coherence regenerated) drawn again"
}

# One training unit: SEED ARM NAME [FLAGS...]; skipped when finished.
train() {
  local seed=$1 arm=$2 name=$3
  shift 3
  [ -e "$out/status/$seed-$name" ] && { note "kept $seed $name"; return 0; }
  rm -rf "${out:?}/runs/$seed/$name" "${out:?}/runs/$seed/$arm-dry"
  julia -t1,0 --gcthreads=1 --project=ml ml/scripts/m2_14.jl train "${inputs[@]}" "$g/m214/control" "$special" \
    "$(kind_dir isa "$seed")" "$(start_sha isa "$seed")" "$out/runs" "$seed" "$arm" "$@" \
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

# One reading: MODEL CORPUS SPLIT DIR decoder|shipped; kept when finished.
batch() {
  local flags=$decoder
  [ "$5" = shipped ] && flags=$shipped
  [ -e "$4/run.json" ] && return 0
  rm -rf "$4"
  mkdir -p "$(dirname "$4")"
  # shellcheck disable=SC2086
  "$inkrec" batch "$1" "$2" "$3" "$4" $flags > /dev/null 2>> "$out/logs/batch.log" ||
    { note "FAILED reading $4"; return 1; }
}

# Concurrent training processes: min(3, 0.9 x M214_MEMORY / the largest
# dry-run peak RSS), at least 1.
concurrency() {
  local peak n cap
  [ -s "$out/dry-rss.tsv" ] || { echo "run the dry step first" >&2; return 1; }
  peak=$(awk '$3 > m { m = $3 } END { print m + 0 }' "$out/dry-rss.tsv")
  (( peak > 0 )) || { echo "no dry-run RSS" >&2; return 1; }
  cap=$(numfmt --from=iec "${M214_MEMORY:?}")
  n=$(( cap * 9 / 10 / peak ))
  (( n > 3 )) && n=3
  (( n < 1 )) && n=1
  echo "$n"
}

# label/seed=model pairs of base and every arm.
pairs() {
  local seed arm
  for seed in "${seeds[@]}"; do
    echo "base/$seed=$(model_of base "$seed")"
    for arm in "${arms[@]}"; do echo "$arm/$seed=$(model_of "$arm" "$seed")"; done
  done
}

guard_decoder=${decoder#--mark-order strokes }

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
      target/release/libinkcommons_preprocess_ffi.so >> "$out/platform.log"
    ;;
  pools)
    check_limits
    check_inputs
    printf '%s\n' "pool control data/synth/m212/control.toml $g/m214/control" \
      "pool school data/synth/m212/school.toml $g/m214/school" \
      "pool special data/synth/m214/special.toml $special --texts data/texts-special.toml" | run_jobs 3 0
    ;;
  dry)
    check_limits
    check_inputs
    for arm in "${trained[@]}"; do
      for b in 1 2; do echo "train 27 $arm $arm-blas$b --dry-run --blas $b"; done
    done | run_jobs 1 0
    for arm in "${trained[@]}"; do
      for b in 1 2; do
        f=$out/runs/27/dry/$arm-blas$b.json
        printf '%s\t%s\t%s\t%s\n' "$arm" "$b" "$(json_get "$f" max_rss_bytes)" "$(json_get "$f" seconds)"
      done
    done > "$out/dry-rss.tsv"
    awk -F'\t' 'NF != 4 || $3 !~ /^[0-9]+$/ || $4 !~ /^[0-9.e+-]+$/ { bad = 1 } END { exit bad }' "$out/dry-rss.tsv" ||
      { echo "incomplete dry-run record: $out/dry-rss.tsv" >&2; exit 1; }
    # [training] blas_threads = 1 unless both arms update at least 1.25x faster with 2.
    awk '{ s[$1, $2] = $4 } END { ok = 1; for (a in s) { split(a, k, SUBSEP); if (k[2] == 1 && s[k[1], 1] < 1.25 * s[k[1], 2]) ok = 0 } print ok ? 2 : 1 }' \
      "$out/dry-rss.tsv" > "$out/blas.txt"
    # S2 and S2c draw the same real words in epoch 1.
    [ "$(json_get "$out/runs/27/dry/S2-blas1.json" epoch1_real_ids_sha256)" = \
      "$(json_get "$out/runs/27/dry/S2c-blas1.json" epoch1_real_ids_sha256)" ] ||
      { echo "S2 and S2c draw different real words" >&2; exit 1; }
    for mode in shipped decoder; do
      d=$out/dry-read/$mode
      rm -rf "$d"
      flags=$decoder
      [ $mode = shipped ] && flags=$shipped
      # shellcheck disable=SC2086
      "$inkrec" batch "$(model_of base 27)" "$g/m24c/tablet" valid "$d" $flags > /dev/null
      awk -F'\t' -v m=$mode 'NR > 1 { s += $NF; n++ } END { printf "%s\t%d\t%.1f\n", m, n, s / 1e9 }' "$d/timings.tsv"
    done > "$out/dry-read.tsv"
    rm -rf "$out/dry-read"
    note "dry run (arm, BLAS threads, peak RSS bytes, seconds): $(tr '\n' ' ' < "$out/dry-rss.tsv"); BLAS threads $(cat "$out/blas.txt"); concurrency $(concurrency) at $M214_MEMORY; readings (mode, samples, seconds): $(tr '\n' ' ' < "$out/dry-read.tsv")"
    ;;
  train)
    check_limits
    check_inputs
    [ -s "$out/blas.txt" ] || { echo "run the dry step first" >&2; exit 1; }
    blas=$(cat "$out/blas.txt")
    for seed in "${seeds[@]}"; do
      for arm in "${trained[@]}"; do echo "train $seed $arm $arm --blas $blas"; done
    done | run_jobs "$(concurrency)" 30
    ;;
  guards)
    check_limits
    check_inputs
    mapfile -t ps < <(pairs)
    for p in "${ps[@]}"; do
      echo "batch ${p#*=} $g/m214/school valid $out/scores/school/${p%%=*} decoder"
    done | run_jobs 4 0
    [ -e "$out/status/guards" ] || {
      rm -rf "$out/scores/guards"
      scripts/m213/guards.sh valid "$out/scores/guards" 4 "$guard_decoder" "$g/m24c/tablet" "$g/m26b/special" \
        "$g/m28/numeric-eval" "$g/m28" "$g/m29" "${ps[@]}" > "$out/logs/guards.log" 2>&1
      touch "$out/status/guards"
    }
    ;;
  dev)
    check_views
    [ -e "$out/status/guards" ] || { echo "copy the host's outputs here first (guards missing)" >&2; exit 1; }
    check_starts
    mapfile -t ps < <(pairs)
    for p in "${ps[@]}"; do [ -f "${p#*=}" ] || { echo "missing checkpoint ${p%%=*}" >&2; exit 1; }; done
    dir=$out/scores
    mkdir -p "$dir"/{dev,cross,rep,nluk-valid}
    writers "$g/plucoll-m213/valid/en/index.jsonl" > "$dir/dev/writers.tsv"
    writers "$g/plucoll-m212/valid/en/index.jsonl" > "$dir/cross/writers.tsv"
    writers "$g/plucoll-sessions/valid/en/index.jsonl" > "$dir/rep/writers.tsv"
    writers "$g/plucoll/valid/en/index.jsonl" > "$dir/nluk-valid/writers.tsv"
    for p in "${ps[@]}"; do
      echo "batch ${p#*=} $g/plucoll-m213 valid $dir/dev/${p%%=*} decoder"
    done | run_jobs "${M214_JOBS:-2}" 0
    for p in "${ps[@]}"; do
      for v in cross:plucoll-m212 rep:plucoll-sessions nluk-valid:plucoll; do
        echo "batch ${p#*=} $g/${v#*:} valid $dir/${v%%:*}/${p%%=*} decoder"
      done
    done | run_jobs "${M214_JOBS:-2}" 0
    julia -t1,0 --project=ml ml/scripts/m2_14_select.jl select "$dir" "$dir/choice.json" --runs "$out/runs" |
      tee -a "$out/progress.log"
    ;;
  test)
    [ $# = 4 ] || { echo "test CANDIDATE_DIR M212_DIR M213_DIR M29_DIR" >&2; exit 2; }
    check_views
    for c in plucoll-m213 plucoll-m212 plucoll; do
      [ -n "$(find "$g/$c/test" -name '*.inkml' -print -quit)" ] ||
        { echo "no $c test ink here: read the test on the maintainer's signal, from a checkout that holds it" >&2; exit 1; }
    done
    readings=eval/readings/plucoll.tsv
    [ -f "$readings" ] || { echo "no $readings" >&2; exit 1; }
    ! grep -q $'\tM2.14\t' "$readings" || { echo "M2.14 already read the test ($readings)" >&2; exit 1; }
    # [test] readings_before: test-cross once (M2.13), test-late twice (M2.12, M2.13).
    [ "$(awk -F'\t' '$3 == "test-cross"' "$readings" | wc -l)" = 1 ] &&
      [ "$(awk -F'\t' '$3 == "test-late"' "$readings" | wc -l)" = 2 ] ||
      { echo "$readings does not hold the readings_before of the rule" >&2; exit 1; }
    [ -e "$out/scores/test-cross" ] && { echo "the test was already read: $out/scores/test-cross" >&2; exit 1; }
    sha256sum "$g/plucoll-m213/test/en/index.jsonl" | grep -q '^3754c9925e666870' ||
      { echo "$g/plucoll-m213/test/en is not the rule's test-cross view" >&2; exit 1; }
    sha256sum "$g/plucoll-m212/test/en/index.jsonl" | grep -q '^811a6aeb12c21bac' ||
      { echo "$g/plucoll-m212/test/en is not the rule's test-late view" >&2; exit 1; }
    [ "$(sha256sum "$4/model.safetensors" | cut -c1-16)" = "$(sha256sum "$(model_of base 27)" | cut -c1-16)" ] ||
      { echo "$4 is not base seed 27 (M2.9)" >&2; exit 1; }
    [ -e "$g/m214/school" ] || "$inksynth" --out "$g/m214/school" --config data/synth/m212/school.toml \
      --exclude-nluk-tokens "$g/m24c/nluk.txt" --read-model "$read_model" > "$out/logs/pool-school-local.log" 2>&1
    (cd "$g/m214/school" && sha256sum --quiet -c "$out/pools/school.index.sha256") ||
      { echo "the local school pool differs from the training host's" >&2; exit 1; }
    dir=$out/scores
    mkdir -p "$dir"/{test-cross,nluk,test-late}
    writers "$g/plucoll-m213/test/en/index.jsonl" > "$dir/test-cross/writers.tsv"
    julia --startup-file=no --project=ml -e 'import JSON
      p = JSON.parsefile(ARGS[1])["sources"][1]["protocol"]
      open(ARGS[2], "w") do io
        for b in p["session_blocks"]["test"], i in 0:b["words"]-1
          println(io, b["first_id"] + i, "\t", b["session"])
        end
      end
      open(ARGS[3], "w") do io
        for s in ("train", "valid"), w in p["strata"][s]
          println(io, w, "\t", s)
        end
      end' "$g/plucoll-m213/manifest.json" "$dir/test-cross/sessions.tsv" "$dir/test-cross/strata.tsv"
    [ "$(cut -f1 "$dir/test-cross/sessions.tsv" | sort)" = "$(cut -f1 "$dir/test-cross/writers.tsv" | sort)" ] ||
      { echo "session blocks do not cover the test-cross words" >&2; exit 1; }
    writers "$g/plucoll/test/en/index.jsonl" > "$dir/nluk/writers-en.tsv"
    writers "$g/plucoll/test/nl/index.jsonl" > "$dir/nluk/writers-nl.tsv"
    writers "$g/plucoll-m212/test/en/index.jsonl" > "$dir/test-late/writers.tsv"
    models=("candidate=$1" "m2.9=$4" "m2.9-shipped=$4" "m2.12=$2" "m2.13=$3")
    for m in "${models[@]}"; do
      l=${m%%=*} f=${m#*=}/model.safetensors k=decoder
      [ "$l" = m2.9-shipped ] && k=shipped
      for v in test-cross:plucoll-m213 nluk:plucoll test-late:plucoll-m212; do
        echo "batch $f $g/${v#*:} test $dir/${v%%:*}/$l $k"
      done
    done | run_jobs "${M214_JOBS:-2}" 0
    for l in candidate=$1 m2.9=$4; do
      echo "batch ${l#*=}/model.safetensors $g/m214/school test $dir/test-school/${l%%=*} decoder"
    done | run_jobs 2 0
    scripts/m213/guards.sh test "$dir/test-guards" "${M214_JOBS:-2}" "$guard_decoder" "$g/m24c/tablet" "$g/m26b/special" \
      "$g/m28/numeric-eval" "$g/m28" "$g/m29" "m2.9/test=$4/model.safetensors" "m2.12/test=$2/model.safetensors" \
      "m2.13/test=$3/model.safetensors" "candidate/test=$1/model.safetensors" > "$out/logs/guards-test.log" 2>&1
    sha256sum "$1/model.safetensors" "$2/model.safetensors" "$3/model.safetensors" "$4/model.safetensors" \
      > "$dir/test-models.sha256"
    commit=$(git rev-parse --short=12 HEAD)
    for v in "test-cross plucoll-m213" "test-late plucoll-m212" "nluk-v1 plucoll"; do
      read -r view corpus <<< "$v"
      for s in en nl; do
        [ -f "$g/$corpus/test/$s/index.jsonl" ] || continue
        printf '%s\tM2.14\t%s\t%s/test/%s\t%s\t%s\n' "$(date -u +%F)" "$view" "$g/$corpus" "$s" \
          "$(sha256sum < "$g/$corpus/test/$s/index.jsonl" | cut -d' ' -f1)" "$commit" >> "$readings"
      done
    done
    note "test read; readings added to $readings; run ml/scripts/m2_14_select.jl test $dir OUT.json [--budget BUDGET.json] (without it: latency pending)"
    ;;
  *) echo "unknown step $step" >&2; exit 2 ;;
esac
seal
