#!/usr/bin/env bash
# M8.11: train, validate, select and test the arms of
# eval/thresholds/m8.11-real-gap.toml. Run from the repository root after
# building the release binaries (inkrec, inksynth, inkcorpus).
#
#   scripts/m8.11.sh corpora     # synthetic corpora and features (see the report)
#   scripts/m8.11.sh train       # 3 seeds x (2 pair models + 4 context models)
#   scripts/m8.11.sh validate    # V1, V2 (end to end) and V3 (Detexify valid)
#   scripts/m8.11.sh dev [ZIP]   # real dev set V4 (volunteer maths `valid`): read with every model, select
#   scripts/m8.11.sh select      # apply the rules, write $WORK/selection.json
#   scripts/m8.11.sh test        # once: real test with the winner and the M8.8 baseline
#
# WORK (default models/m8.11) holds models and results, JOBS (default 2) the
# number of trainings at a time, THREADS (default 3) the BLAS threads of each.
set -euo pipefail
WORK=${WORK:-models/m8.11}
JOBS=${JOBS:-2}
THREADS=${THREADS:-3}
BIN=${BIN:-target/release}
G=data/generated
RULES=eval/thresholds/m8.11-real-gap.toml
SEEDS=(7 8 9)
ARMS=(baseline a b ab)
VOLUNTEER=$G/inkcommons-volunteer-math

pairs_features() { case $1 in baseline | b) echo $G/math-v1-pairs ;; a | ab) echo $G/math-realism-v1-pairs ;; esac; }
pair_arm() { case $1 in baseline | b) echo baseline ;; a | ab) echo a ;; esac; }
extra() { case $1 in b | ab) echo "--extra-train $G/detexify-v1-pairs" ;; *) echo "" ;; esac; }

# Run the given commands, JOBS at a time; fail if one fails.
pool() {
  local pids=() status=0
  for cmd in "$@"; do
    bash -c "$cmd" &
    pids+=($!)
    if [ "${#pids[@]}" -ge "$JOBS" ]; then
      wait "${pids[0]}" || status=1
      pids=("${pids[@]:1}")
    fi
  done
  for p in "${pids[@]}"; do wait "$p" || status=1; done
  return $status
}

train_cmd() { # kind arm seed features extra
  local out=$WORK/$2/$3/$1
  [ -e "$out/$1.safetensors" ] && return 0
  rm -rf "$out"
  mkdir -p "$(dirname "$out")"
  local batch=256
  [ "$1" = pairs ] && batch=1024
  echo "nice -n 10 julia --project=ml ml/scripts/stroke_model.jl $1 --features $4 --out $out \
    --seed $3 --threads $THREADS --batch-size $batch --epochs 40 --patience 6 $5 > $out.log 2>&1"
}

read_set() { # arm seed corpus split name
  local m=$WORK/$1/$2 out=$WORK/$1/$2/eval/$5
  [ -e "$out/scores.tsv" ] && return 0
  rm -rf "$out"
  mkdir -p "$(dirname "$out")"
  "$BIN/inkrec" math-recognize "$m/pairs" "$m/context" "$3" "$4" "$out" --candidates 5 > "$out.log"
  "$BIN/inkrec" score-math "$out/references" "$out/hypotheses" > "$out/scores.tsv"
}

case ${1:-} in
corpora)
  [ -d $G/math-v1 ] || "$BIN/inksynth" math --out $G/math-v1
  [ -d $G/math-v1-pairs ] || "$BIN/inkrec" math-pairs $G/math-v1 $G/math-v1-pairs
  [ -d $G/math-v1-symbols ] || "$BIN/inkrec" math-symbols $G/math-v1 $G/math-v1-symbols
  for c in math-realism math-realism-valid; do
    [ -d $G/$c-v1 ] || "$BIN/inksynth" math --config data/synth/$c.toml --out $G/$c-v1
    [ -d $G/$c-v1-pairs ] || "$BIN/inkrec" math-pairs $G/$c-v1 $G/$c-v1-pairs
  done
  [ -d $G/detexify-v1 ] || "$BIN/inkcorpus" convert --format detexify --input data/raw/detexify-data \
    --dataset detexify-data --out $G/detexify-v1
  [ -d $G/detexify-v1-pairs ] || "$BIN/inkrec" math-pairs $G/detexify-v1 $G/detexify-v1-pairs
  [ -d $G/detexify-v1-symbols ] || "$BIN/inkrec" math-symbols $G/detexify-v1 $G/detexify-v1-symbols
  ;;
train)
  cmds=()
  for s in "${SEEDS[@]}"; do
    for a in baseline a; do
      c=$(train_cmd pairs "$a" "$s" "$(pairs_features $a)" "") && [ -n "$c" ] && cmds+=("$c")
    done
    for a in "${ARMS[@]}"; do
      c=$(train_cmd context "$a" "$s" "$(pairs_features $a)" "$(extra $a)") && [ -n "$c" ] && cmds+=("$c")
    done
  done
  pool "${cmds[@]}"
  for s in "${SEEDS[@]}"; do
    for a in b ab; do
      [ -e "$WORK/$a/$s/pairs" ] || ln -s "../../$(pair_arm $a)/$s/pairs" "$WORK/$a/$s/pairs"
    done
  done
  ;;
symbols)
  # Side measurement: the isolated classifier with Detexify train.
  cmds=()
  for s in "${SEEDS[@]}"; do
    out=$WORK/symbols/$s
    [ -e "$out/symbols.safetensors" ] && continue
    rm -rf "$out"
    mkdir -p "$WORK/symbols"
    cmds+=("nice -n 10 julia --project=ml ml/scripts/symbols.jl --features $G/math-v1-symbols \
      --extra-train $G/detexify-v1-symbols --out $out --seed $s --threads $THREADS > $out.log 2>&1 && \
      julia --project=ml ml/scripts/symbols.jl evaluate --model $out/symbols.safetensors \
      --features $G/detexify-v1-symbols --split valid --out $out/detexify-valid.json")
  done
  pool "${cmds[@]}"
  ;;
validate)
  for a in "${ARMS[@]}"; do
    for s in "${SEEDS[@]}"; do
      read_set "$a" "$s" $G/math-v1 valid v1
      read_set "$a" "$s" $G/math-realism-valid-v1 valid v2
      out=$WORK/$a/$s/eval/v3.json
      [ -e "$out" ] || julia --project=ml ml/scripts/stroke_model.jl evaluate \
        --model "$WORK/$a/$s/context/context.safetensors" --features $G/detexify-v1-pairs \
        --split valid --out "$out"
    done
  done
  out=$WORK/m8.8/eval/v3.json
  mkdir -p "$WORK/m8.8/eval"
  [ -e "$out" ] || julia --project=ml ml/scripts/stroke_model.jl evaluate \
    --model models/m8.8-context/context.safetensors --features $G/detexify-v1-pairs \
    --split valid --out "$out"
  ;;
dev)
  # Real dev set: prompt list v2 sessions, which the loader puts in the
  # `valid` split of the volunteer maths corpus (list v1 is `test`). With a
  # ZIP, add it with scripts/add-math-capture.sh first.
  [ -n "${2:-}" ] && scripts/add-math-capture.sh "$2"
  [ -e "$VOLUNTEER/valid/index.jsonl" ] || { echo "no dev (valid) split in $VOLUNTEER" >&2; exit 1; }
  for a in "${ARMS[@]}"; do
    for s in "${SEEDS[@]}"; do
      rm -rf "$WORK/$a/$s/eval/v4"
      read_set "$a" "$s" "$VOLUNTEER" valid v4
    done
  done
  "$0" select
  ;;
select)
  julia --project=ml ml/scripts/m8_11_select.jl "$RULES" "$WORK" "$WORK/selection.json"
  ;;
test)
  # The real test set is read once. A second run refuses.
  [ -e "$WORK/test" ] && { echo "$WORK/test exists: the test set was already read" >&2; exit 1; }
  [ -e "$WORK/selection.json" ] || { echo "run select first" >&2; exit 1; }
  arm=$(julia --project=ml -e 'import JSON; s = JSON.parsefile(ARGS[1]); print(s["winner"], "/", s["seed"])' "$WORK/selection.json")
  mkdir -p "$WORK/test"
  for name in winner baseline; do
    if [ $name = winner ]; then p=$WORK/$arm/pairs c=$WORK/$arm/context; else p=models/m8.8-pairs c=models/m8.8-context; fi
    out=$WORK/test/$name
    "$BIN/inkrec" math-recognize "$p" "$c" "$VOLUNTEER" test "$out" --candidates 5 > "$out.log"
    "$BIN/inkrec" score-math "$out/references" "$out/hypotheses" > "$out/scores.tsv"
    "$BIN/inkrec" score-math "$out/references" "$out/hypotheses" --per-file > "$out/per-file.tsv"
  done
  echo "winner $arm"
  ;;
*)
  sed -n '2,15p' "$0"
  exit 1
  ;;
esac
