#!/usr/bin/env bash
# M2.13 steps (eval/thresholds/m2.13-lines.toml). Run from the repository root:
#
#   scripts/m213/run.sh OUT STEP [ARGS...]
#
# On the training host, launch.sh runs these steps under the [compute]
# limits; never start them by hand there. Public and synthetic data only:
#   limits          check the limits and the staged inputs only
#   build           inkrec, inksynth and the preprocessing library (cargo -j4)
#                   and the Julia environment; versions and hashes to
#                   OUT/platform.log
#   pools           the M2.12 control and school pools, with their coherence
#                   checks, into data/generated/m212 (never copied back);
#                   their manifests and index hashes to OUT/pools; with staged
#                   documents, the filtered document-line pool of [documents]
#                   (ml/scripts/m2_13.jl doclines)
#   dry             seed 27, arms C and I-D (I without documents): one update
#                   on the 32 longest samples with 1 and with 2 BLAS threads,
#                   one process at a time; peak RSS to OUT/dry-rss.tsv, the
#                   BLAS choice of [training] to OUT/blas.txt; and the cost
#                   of one plain and one TTA-3 reading of the synthetic tablet
#                   valid split to OUT/dry-read.tsv
#   train           the arms of [arms] x 3 seeds from their starts,
#                   concurrency() processes at a time
#   guards          the synthetic guards (scripts/m213/guards.sh valid) and
#                   the school pool's valid split of base and every
#                   checkpoint, with [decoder], 4 workers
# On the maintainer's machine, from a checkout holding the PluColl views
# (never staged on the training host), with the host's OUT copied back:
#   dev             valid-new, valid-cross, valid-rep, NLUK v1 valid session 1
#                   and the 447 synthetic documents valid lines (amendment 1,
#                   secondary) of base and every checkpoint, with [decoder],
#                   M213_JOBS workers (default 2), then the selection,
#                   OUT/scores/choice.json
#   test CANDIDATE_DIR M212_DIR M29_DIR
#                   the single test reading, on the maintainer's signal only,
#                   after scripts/m213/budget.sh passed: test-cross, NLUK v1
#                   test (en, nl) and test-late with the candidate, M2.9 and
#                   the M2.12 candidate ([decoder]) and M2.9 with the shipped
#                   decoder; the synthetic test views; the documents test
#                   lines (amendment 1, refused when M2.13 already read them);
#                   then it adds the readings to eval/readings/plucoll.tsv and
#                   eval/readings/synthetic-documents.tsv
# dev and test need M213_DOCUMENTS (the documents corpus of the training
# pool, its valid and test splits) and, for dev, M213_DROPPED_VALID (the
# filter's dropped-valid.txt).
#
# Every step is resumable (OUT/status), logs to OUT/logs and OUT/progress.log,
# and ends by rewriting OUT/outputs.sha256 over every output file. "base" is
# the M2.9 delayed checkpoint of each seed (models/m213-start/SEED); arms I
# and I-D start from the M2.12 I-SA checkpoint (models/m213-start-isa/SEED).
# Hashes: start.tsv.
set -euo pipefail
[ $# -ge 2 ] || { sed -n 2,52p "$0" >&2; exit 2; }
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
rule=eval/thresholds/m2.13-lines.toml
seeds=(7 17 27)
base_arms=(C SA I)
doc_arms=(D D-SA I-D)  # amendment 1: no arm U
read_model=models/m29/27/delayed
documents=$g/m213/documents
dropped=$g/m213/dropped.txt
# [decoder] of the rule, read once: the final reading (TTA-3) and the
# shipped decoder (reported only).
decoder=$(sed -n 's/^flags = "\(.*\)"$/\1/p' "$rule" | head -1)
shipped=$(sed -n 's/^shipped = "\(.*\)"$/\1/p' "$rule" | head -1)
[ "$decoder" = "--mark-order strokes --tta 3 --beam 4 --lm $lm 4 0.6 1.5 1.0" ] ||
  { echo "unexpected [decoder] flags in $rule: $decoder" >&2; exit 1; }
inputs=("$g/m24c/tablet" "$g/m28/robust" "$g/m29/robust" "$g/m27b/numeric" "$g/m29/numeric"
        "$g/m26b/special" "$g/m29/special" "$g/plucoll" "$g/plucoll-sessions" "$g/m24c/nluk.txt" data/texts.toml)
note() { echo "$(date -u) $*" | tee -a "$out/progress.log"; }
# launch.sh: this process leads the group the watcher pauses.
[ -e "$top/pids" ] && echo "pgid $(ps -o pgid= $$ | tr -d ' ')" >> "$top/pids"

start_kind() { [[ ${2:-} == I || ${2:-} == I-D ]] && echo m213-start-isa || echo m213-start; }
start_dir() { echo "models/$(start_kind "$@")/$1"; }
start_sha() { awk -v k="$(start_kind "$@")" -v s="$1" '$1 == k && $2 == s { print $3 }' "$top/start.tsv"; }
with_documents() { [ -d "$documents" ]; }
# Document arms: staged documents on the host, their checkpoints locally.
arms() { if with_documents || [ -d "$out/runs/27/D" ]; then echo "${base_arms[@]}" "${doc_arms[@]}"; else echo "${base_arms[@]}"; fi; }

# Limits seen from inside: the CPUs of M213_CPUS (default 8-15), nice 19 and
# the step scope's MemoryMax (M213_MEMORY) without swap.
check_limits() {
  local cpus nice cg want
  cpus=$(taskset -pc $$ | sed 's/.*: //')
  nice=$(ps -o ni= -p $$ | tr -d ' ')
  want=$(numfmt --from=iec "${M213_MEMORY:?launch.sh sets M213_MEMORY}")
  [ "$cpus" = "${M213_CPUS:-8-15}" ] || { echo "CPU affinity $cpus, expected ${M213_CPUS:-8-15}" >&2; exit 1; }
  [ "$nice" = 19 ] || { echo "nice $nice, expected 19" >&2; exit 1; }
  cg=/sys/fs/cgroup$(awk -F: '$1 == "0" { print $3 }' /proc/self/cgroup)
  [ "$(cat "$cg/memory.max" 2>/dev/null)" = "$want" ] && [ "$(cat "$cg/memory.swap.max" 2>/dev/null)" = 0 ] ||
    { echo "cgroup $cg: memory.max and memory.swap.max are not $M213_MEMORY and 0" >&2; exit 1; }
  echo "$(date -u) $step: cpus $cpus, nice $nice, memory.max $want, cgroup $cg" >> "$out/platform.log"
}

# Host steps: no PluColl validation or test ink at all, no ink but
# data/generated and the committed synthetic fixtures, staged inputs
# unchanged and none private.
check_inputs() {
  local unexpected c
  for c in plucoll plucoll-sessions plucoll-m212 plucoll-m213; do
    for s in valid test; do
      [ -z "$(find "$g/$c/$s" -name '*.inkml' -print -quit 2>/dev/null)" ] ||
        { echo "PluColl $s ink in $g/$c: it never goes to the training host" >&2; exit 1; }
    done
  done
  [ ! -e "$documents/test" ] || { echo "the documents test split is staged" >&2; exit 1; }
  unexpected=$(comm -23 <(find . \( -path ./data/generated -o -path ./.julia -o -path ./target \) -prune -o -name '*.inkml' -print | sed 's|^./||' | sort) \
    <(git ls-files '*.inkml' | sort) | head -1)
  [ -z "$unexpected" ] || { echo "unexpected ink outside data/generated: $unexpected" >&2; exit 1; }
  if [ -f "$top/inputs.sha256" ]; then
    (cd "$top" && sha256sum --quiet -c inputs.sha256)
    ! grep -q -e inkcommons-private -e /captures/ "$top/inputs.sha256" || { echo "private input listed" >&2; exit 1; }
  fi
}

# Local steps: the PluColl views of the rule, with their pinned indexes.
check_views() {
  local f want
  while read -r f want; do
    [ -f "$f" ] && sha256sum "$f" | grep -q "^$want" || { echo "$f is not the rule's view ($want)" >&2; exit 1; }
  done <<EOF
$g/plucoll-m213/valid/en/index.jsonl 6c85f15757c57914
$g/plucoll-m212/valid/en/index.jsonl ae6996effcc44ae7
$g/plucoll-sessions/valid/en/index.jsonl 55c0dc36
EOF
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

json_get() { # FILE KEY... -> the value at that path
  julia --startup-file=no --project=ml -e 'import JSON; let v = JSON.parsefile(ARGS[1]); for k in ARGS[2:end]; v = v[k]; end; print(v); end' "$@"
}

writers() { # index.jsonl -> id<TAB>hand (public PluColl writer hashes)
  julia --startup-file=no --project=ml -e 'import JSON; for l in eachline(ARGS[1]); r = JSON.parse(l); println(r["id"], "\t", r["hand"]); end' "$1"
}

# One inksynth pool of data/synth/m212: NAME; kept when finished.
pool() {
  local name=$1 dir=$g/m212/$1
  [ -e "$out/status/pool-$name" ] && { note "kept pool $name"; return 0; }
  rm -rf "$dir"
  "$inksynth" --out "$dir" --config "data/synth/m212/$name.toml" --exclude-nluk-tokens "$g/m24c/nluk.txt" \
    --read-model "$read_model" > "$out/logs/pool-$name.log" 2>&1 ||
    { note "FAILED pool $name (log $out/logs/pool-$name.log)"; return 1; }
  cp "$dir/manifest.json" "$out/pools/$name.json"
  (cd "$dir" && find . -name index.jsonl -print0 | sort -z | xargs -0 sha256sum) > "$out/pools/$name.index.sha256"
  touch "$out/status/pool-$name"
  note "pool $name: $(json_get "$dir/manifest.json" coherence regenerated) drawn again"
}

# The document-line pool, filtered by the dropped lines of #388 (amendment 1: no unfiltered pool).
doc_lines() {
  local name=$1
  [ -e "$out/status/pool-$name" ] && { note "kept pool $name"; return 0; }
  rm -rf "${g:?}/m213/$name"
  julia -t1,0 --project=ml ml/scripts/m2_13.jl doclines "$documents" "$g/m24c/nluk.txt" data/texts.toml \
    "$g/m213/$name" --dropped "$dropped" > "$out/logs/pool-$name.log" 2>&1 ||
    { note "FAILED pool $name (log $out/logs/pool-$name.log)"; return 1; }
  cp "$g/m213/$name/doclines.json" "$out/pools/$name.json"
  touch "$out/status/pool-$name"
  note "pool $name: $(tail -n 1 "$out/logs/pool-$name.log")"
}

# One training unit: SEED ARM NAME [FLAGS...]; skipped when finished.
train() {
  local seed=$1 arm=$2 name=$3 docs=-
  shift 3
  [ -e "$out/status/$seed-$name" ] && { note "kept $seed $name"; return 0; }
  rm -rf "${out:?}/runs/$seed/$name" "${out:?}/runs/$seed/$arm-dry"
  with_documents && docs=$g/m213/docs
  julia -t1,0 --gcthreads=1 --project=ml ml/scripts/m2_13.jl train "${inputs[@]}" "$g/m212/control" "$docs" \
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

# Concurrent training processes: min(3, 0.9 x M213_MEMORY / the largest
# dry-run peak RSS), at least 1.
concurrency() {
  local peak n cap
  [ -s "$out/dry-rss.tsv" ] || { echo "run the dry step first" >&2; return 1; }
  peak=$(awk '$3 > m { m = $3 } END { print m + 0 }' "$out/dry-rss.tsv")
  (( peak > 0 )) || { echo "no dry-run RSS" >&2; return 1; }
  cap=$(numfmt --from=iec "${M213_MEMORY:?}")
  n=$(( cap * 9 / 10 / peak ))
  (( n > 3 )) && n=3
  (( n < 1 )) && n=1
  echo "$n"
}

# label=model pairs of base and every checkpoint.
pairs() {
  local seed arm
  for seed in "${seeds[@]}"; do
    echo "base/$seed=$(start_dir "$seed")/model.safetensors"
    for arm in $(arms); do echo "$arm/$seed=$out/runs/$seed/$arm/model.safetensors"; done
  done
}

# The documents views of amendment 1, built locally from M213_DOCUMENTS (a
# copy of the training pool's documents corpus, its valid and test splits):
# valid, the 447 lines the filter kept (M213_DROPPED_VALID, the filter's
# dropped-valid.txt), a secondary signal; test, every line, read once.
docs_view() {
  local split=$1 v=$g/m213/docs-$1 opt=() want
  [ -n "${M213_DOCUMENTS:-}" ] || { echo "set M213_DOCUMENTS to the documents corpus (valid and test)" >&2; exit 1; }
  want=$(json_get "$out/pools/docs.json" documents_manifest_sha256)
  [ "$(sha256sum < "$M213_DOCUMENTS/manifest.json" | cut -d' ' -f1)" = "$want" ] ||
    { echo "$M213_DOCUMENTS is not the documents corpus of the training pool" >&2; exit 1; }
  if [ "$split" = valid ]; then
    [ -n "${M213_DROPPED_VALID:-}" ] || { echo "set M213_DROPPED_VALID to the filter's dropped-valid.txt" >&2; exit 1; }
    opt=(--dropped "$M213_DROPPED_VALID")
  fi
  [ -e "$v/manifest.json" ] ||
    julia -t1,0 --project=ml ml/scripts/m2_13.jl docview "$M213_DOCUMENTS" "$split" data/texts.toml "$v" "${opt[@]}" |
      tee -a "$out/progress.log"
  [ "$split" = test ] || [ "$(json_get "$v/manifest.json" lines)" = 447 ] ||
    { echo "$v: not the 447 kept valid lines of amendment 1" >&2; exit 1; }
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
    printf 'pool %s\n' control school | run_jobs 2 0
    if with_documents; then
      [ -f "$dropped" ] || { echo "no $dropped: the filter's dropped lines" >&2; exit 1; }
      doc_lines docs
    fi
    ;;
  dry)
    check_limits
    check_inputs
    dry_arms=(C I)
    with_documents && dry_arms=(C I-D)
    for arm in "${dry_arms[@]}"; do
      for b in 1 2; do echo "train 27 $arm $arm-blas$b --dry-run --blas $b"; done
    done | run_jobs 1 0
    for arm in "${dry_arms[@]}"; do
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
    # Reading cost, for the scoring estimate: base seed 27 on the synthetic tablet valid split.
    for mode in shipped decoder; do
      d=$out/dry-read/$mode
      rm -rf "$d"
      flags=$decoder
      [ $mode = shipped ] && flags=$shipped
      # shellcheck disable=SC2086
      "$inkrec" batch "$(start_dir 27)/model.safetensors" "$g/m24c/tablet" valid "$d" $flags > /dev/null
      # Samples and recognition seconds (timings.tsv, nanoseconds per sample).
      awk -F'\t' -v m=$mode 'NR > 1 { s += $NF; n++ } END { printf "%s\t%d\t%.1f\n", m, n, s / 1e9 }' "$d/timings.tsv"
    done > "$out/dry-read.tsv"
    rm -rf "$out/dry-read"
    note "dry run (arm, BLAS threads, peak RSS bytes, seconds): $(tr '\n' ' ' < "$out/dry-rss.tsv"); BLAS threads $(cat "$out/blas.txt"); concurrency $(concurrency) at $M213_MEMORY; readings (mode, samples, seconds): $(tr '\n' ' ' < "$out/dry-read.tsv")"
    ;;
  train)
    check_limits
    check_inputs
    [ -s "$out/blas.txt" ] || { echo "run the dry step first" >&2; exit 1; }
    blas=$(cat "$out/blas.txt")
    for seed in "${seeds[@]}"; do
      for arm in $(arms); do echo "train $seed $arm $arm --blas $blas"; done
    done | run_jobs "$(concurrency)" 30
    ;;
  guards)
    check_limits
    check_inputs
    mapfile -t ps < <(pairs)
    for p in "${ps[@]}"; do
      echo "batch ${p#*=} $g/m212/school valid $out/scores/school/${p%%=*} decoder"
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
    for a in $(arms); do for s in "${seeds[@]}"; do
      [ -f "$out/runs/$s/$a/model.safetensors" ] || { echo "missing checkpoint $s/$a" >&2; exit 1; }
    done; done
    dir=$out/scores
    mkdir -p "$dir"/{dev,cross,rep,nluk-valid}
    writers "$g/plucoll-m213/valid/en/index.jsonl" > "$dir/dev/writers.tsv"
    writers "$g/plucoll-m212/valid/en/index.jsonl" > "$dir/cross/writers.tsv"
    writers "$g/plucoll-sessions/valid/en/index.jsonl" > "$dir/rep/writers.tsv"
    writers "$g/plucoll/valid/en/index.jsonl" > "$dir/nluk-valid/writers.tsv"
    mapfile -t ps < <(pairs)
    for p in "${ps[@]}"; do
      echo "batch ${p#*=} $g/plucoll-m213 valid $dir/dev/${p%%=*} decoder"
    done | run_jobs "${M213_JOBS:-2}" 0
    for p in "${ps[@]}"; do
      for v in cross:plucoll-m212 rep:plucoll-sessions nluk-valid:plucoll; do
        echo "batch ${p#*=} $g/${v#*:} valid $dir/${v%%:*}/${p%%=*} decoder"
      done
    done | run_jobs "${M213_JOBS:-2}" 0
    # Amendment 1: the synthetic documents valid lines, a secondary signal only.
    docs_view valid
    for p in "${ps[@]}"; do
      echo "batch ${p#*=} $g/m213/docs-valid valid $dir/docs-valid/${p%%=*} decoder"
    done | run_jobs "${M213_JOBS:-2}" 0
    julia -t1,0 --project=ml ml/scripts/m2_13_select.jl select "$dir" "$dir/choice.json" --runs "$out/runs" |
      tee -a "$out/progress.log"
    ;;
  test)
    [ $# = 3 ] || { echo "test CANDIDATE_DIR M212_DIR M29_DIR" >&2; exit 2; }
    check_views
    for c in plucoll-m213 plucoll-m212 plucoll; do
      [ -n "$(find "$g/$c/test" -name '*.inkml' -print -quit)" ] ||
        { echo "no $c test ink here: read the test on the maintainer's signal, from a checkout that holds it" >&2; exit 1; }
    done
    readings=eval/readings/plucoll.tsv
    [ -f "$readings" ] || { echo "no $readings: the START record writes it from git history" >&2; exit 1; }
    ! grep -q $'\tM2.13\t' "$readings" || { echo "M2.13 already read the test ($readings)" >&2; exit 1; }
    [ -e "$out/scores/test-cross" ] && { echo "the test was already read: $out/scores/test-cross" >&2; exit 1; }
    # Amendment 1: the documents test, read once (the inkrec page-score counter and columns).
    doc_readings=eval/readings/synthetic-documents.tsv
    [ -f "$doc_readings" ] || { echo "no $doc_readings" >&2; exit 1; }
    [ -n "${M213_DOCUMENTS:-}" ] || { echo "set M213_DOCUMENTS to the documents corpus (valid and test)" >&2; exit 1; }
    doc_test_index=$(sha256sum < "$M213_DOCUMENTS/test/index.jsonl" | cut -d' ' -f1)
    [ "$doc_test_index" = "$(json_get "$M213_DOCUMENTS/manifest.json" splits test index_sha256)" ] ||
      { echo "$M213_DOCUMENTS/test differs from its manifest" >&2; exit 1; }
    ! awk -F'\t' -v i="$doc_test_index" '$2 == "M2.13" && $4 == i { found = 1 } END { exit !found }' "$doc_readings" ||
      { echo "M2.13 already read the documents test ($doc_readings): it is read once" >&2; exit 1; }
    [ ! -e "$out/scores/docs-test" ] || { echo "the documents test was already read: $out/scores/docs-test" >&2; exit 1; }
    [ -s "$out/budget/budget.json" ] || { echo "run scripts/m213/budget.sh first (the last step before the test)" >&2; exit 1; }
    sha256sum "$g/plucoll-m213/test/en/index.jsonl" | grep -q '^3754c9925e666870' ||
      { echo "$g/plucoll-m213/test/en is not the rule's test-cross view" >&2; exit 1; }
    sha256sum "$g/plucoll-m212/test/en/index.jsonl" | grep -q '^811a6aeb12c21bac' ||
      { echo "$g/plucoll-m212/test/en is not the rule's test-late view" >&2; exit 1; }
    [ -e "$g/m212/school" ] || "$inksynth" --out "$g/m212/school" --config data/synth/m212/school.toml \
      --exclude-nluk-tokens "$g/m24c/nluk.txt" --read-model "$read_model" > "$out/logs/pool-school-local.log" 2>&1
    (cd "$g/m212/school" && sha256sum --quiet -c "$out/pools/school.index.sha256") ||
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
    models=("candidate=$1" "m2.9=$3" "m2.9-shipped=$3" "m2.12=$2")
    for m in "${models[@]}"; do
      l=${m%%=*} f=${m#*=}/model.safetensors k=decoder
      [ "$l" = m2.9-shipped ] && k=shipped
      for v in test-cross:plucoll-m213 nluk:plucoll test-late:plucoll-m212; do
        echo "batch $f $g/${v#*:} test $dir/${v%%:*}/$l $k"
      done
    done | run_jobs "${M213_JOBS:-2}" 0
    for l in candidate=$1 m2.9=$3; do
      echo "batch ${l#*=}/model.safetensors $g/m212/school test $dir/test-school/${l%%=*} decoder"
    done | run_jobs 2 0
    docs_view test
    for m in "candidate=$1" "m2.9=$3" "m2.12=$2"; do
      echo "batch ${m#*=}/model.safetensors $g/m213/docs-test test $dir/docs-test/${m%%=*} decoder"
    done | run_jobs "${M213_JOBS:-2}" 0
    scripts/m213/guards.sh test "$dir/test-guards" "${M213_JOBS:-2}" "$guard_decoder" "$g/m24c/tablet" "$g/m26b/special" \
      "$g/m28/numeric-eval" "$g/m28" "$g/m29" "m2.9/test=$3/model.safetensors" "m2.12/test=$2/model.safetensors" \
      "candidate/test=$1/model.safetensors" > "$out/logs/guards-test.log" 2>&1
    sha256sum "$1/model.safetensors" "$2/model.safetensors" "$3/model.safetensors" > "$dir/test-models.sha256"
    commit=$(git rev-parse --short=12 HEAD)
    for v in "test-cross plucoll-m213" "test-late plucoll-m212" "nluk-v1 plucoll"; do
      read -r view corpus <<< "$v"
      for s in en nl; do
        [ -f "$g/$corpus/test/$s/index.jsonl" ] || continue
        printf '%s\tM2.13\t%s\t%s/test/%s\t%s\t%s\n' "$(date -u +%F)" "$view" "$g/$corpus" "$s" \
          "$(sha256sum < "$g/$corpus/test/$s/index.jsonl" | cut -d' ' -f1)" "$commit" >> "$readings"
      done
    done
    printf '%s\tM2.13\t%s\t%s\t%s\n' "$(date -u +%F)" "$(basename "$M213_DOCUMENTS")/test (M2.13 docs-test line view)" \
      "$doc_test_index" "$commit" >> "$doc_readings"
    note "test read; readings added to $readings and $doc_readings; run ml/scripts/m2_13_select.jl test $dir OUT.json --budget $out/budget/budget.json"
    ;;
  *) echo "unknown step $step" >&2; exit 2 ;;
esac
seal
