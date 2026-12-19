#!/usr/bin/env bash
# M8.12: train, validate, select and test the arms of
# eval/thresholds/m8.12-targeted.toml. Run from the repository root after
# building the release binaries (inkrec, inksynth).
#
#   scripts/m8.12.sh corpora     # synthetic corpora and features
#   scripts/m8.12.sh train       # 4 arms x 3 seeds x (pair model + context model)
#   scripts/m8.12.sh baseline    # link the M8.11 arm A models as the baseline arm
#   scripts/m8.12.sh validate    # V1, V2 and V5 (synthetic, end to end)
#   scripts/m8.12.sh dev         # real dev set V4 (volunteer maths `valid`, list v2)
#   scripts/m8.12.sh select      # apply the rules, write $WORK/selection.json
#   scripts/m8.12.sh test [ZIP]  # once: real test list v3 with the winner and the M8.11 preview
#
# WORK (default models/m8.12) holds models and results, JOBS (default 2) the
# number of trainings at a time, THREADS (default 3) the BLAS threads of each.
# Training runs on a remote host with scripts/m812/ (see its README).
set -euo pipefail
WORK=${WORK:-models/m8.12}
M811=${M811:-models/m8.11}
JOBS=${JOBS:-2}
THREADS=${THREADS:-3}
BIN=${BIN:-target/release}
G=data/generated
RULES=eval/thresholds/m8.12-targeted.toml
SEEDS=(7 8 9)
TRAINED=(o s d osd)
ARMS=(baseline "${TRAINED[@]}")
VOLUNTEER=$G/inkcommons-volunteer-math
# The M8.11 preview (arm A, seed 7), the reference of the real test.
PREVIEW=$M811/a/7

features() { echo "$G/math-m812-$1-v1-pairs"; }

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

train_cmd() { # kind arm seed
  local out=$WORK/$2/$3/$1
  [ -e "$out/$1.safetensors" ] && return 0
  rm -rf "$out"
  mkdir -p "$(dirname "$out")"
  local batch=256
  [ "$1" = pairs ] && batch=1024
  echo "nice -n 10 julia --project=ml ml/scripts/stroke_model.jl $1 --features $(features "$2") --out $out \
    --seed $3 --threads $THREADS --batch-size $batch --epochs 40 --patience 6 > $out.log 2>&1"
}

read_set() { # arm seed corpus split name [--list V]
  local m=$WORK/$1/$2 out=$WORK/$1/$2/eval/$5
  [ -e "$out/scores.tsv" ] && return 0
  rm -rf "$out"
  mkdir -p "$(dirname "$out")"
  "$BIN/inkrec" math-recognize "$m/pairs" "$m/context" "$3" "$4" "$out" --candidates 5 "${@:6}" > "$out.log"
  "$BIN/inkrec" score-math "$out/references" "$out/hypotheses" > "$out/scores.tsv"
}

case ${1:-} in
corpora)
  for c in o s d osd valid; do
    [ -d $G/math-m812-$c-v1 ] || "$BIN/inksynth" math --config data/synth/math-m812-$c.toml --out $G/math-m812-$c-v1
    [ -d $G/math-m812-$c-v1-pairs ] || "$BIN/inkrec" math-pairs $G/math-m812-$c-v1 $G/math-m812-$c-v1-pairs
  done
  # V1 and V2 come from M8.11 (scripts/m8.11.sh corpora).
  for c in math-v1 math-realism-valid-v1; do
    [ -d $G/$c ] || { echo "missing $G/$c: run scripts/m8.11.sh corpora" >&2; exit 1; }
  done
  ;;
train)
  cmds=()
  for s in "${SEEDS[@]}"; do
    for a in "${TRAINED[@]}"; do
      for k in pairs context; do
        c=$(train_cmd $k "$a" "$s") && [ -n "$c" ] && cmds+=("$c")
      done
    done
  done
  pool "${cmds[@]}"
  ;;
baseline)
  for s in "${SEEDS[@]}"; do
    mkdir -p "$WORK/baseline/$s"
    for k in pairs context; do
      [ -e "$M811/a/$s/$k/$k.safetensors" ] || { echo "missing $M811/a/$s/$k" >&2; exit 1; }
      [ -e "$WORK/baseline/$s/$k" ] || ln -s "$(realpath "$M811/a/$s/$k")" "$WORK/baseline/$s/$k"
    done
  done
  ;;
validate)
  for a in "${ARMS[@]}"; do
    for s in "${SEEDS[@]}"; do
      read_set "$a" "$s" $G/math-v1 valid v1
      read_set "$a" "$s" $G/math-realism-valid-v1 valid v2
      read_set "$a" "$s" $G/math-m812-valid-v1 valid v5
    done
  done
  ;;
dev)
  # Real dev set: prompt list v2 sessions, the `valid` split of the volunteer
  # maths corpus. Lists 1 and 3 are `test` and never read here.
  [ -e "$VOLUNTEER/valid/index.jsonl" ] || { echo "no dev (valid) split in $VOLUNTEER" >&2; exit 1; }
  for a in "${ARMS[@]}"; do
    for s in "${SEEDS[@]}"; do
      read_set "$a" "$s" "$VOLUNTEER" valid v4 --list 2
    done
  done
  ;;
select)
  julia --project=ml ml/scripts/m8_12_select.jl "$RULES" "$WORK" "$WORK/selection.json"
  ;;
test)
  # The list v3 test is read once. A second run refuses. List v1 is never read.
  [ -e "$WORK/test" ] && { echo "$WORK/test exists: the test set was already read" >&2; exit 1; }
  [ -e "$WORK/selection.json" ] || { echo "run select first" >&2; exit 1; }
  [ -n "${2:-}" ] && scripts/add-math-capture.sh "$2"
  grep -q '"prompt": *"t[0-9]' "$VOLUNTEER/test/index.jsonl" 2>/dev/null ||
    { echo "no list v3 formula in $VOLUNTEER/test" >&2; exit 1; }
  arm=$(julia --project=ml -e 'import JSON; s = JSON.parsefile(ARGS[1]); print(s["winner"], "/", s["seed"])' "$WORK/selection.json")
  mkdir -p "$WORK/test"
  for name in winner preview; do
    if [ $name = winner ]; then m=$WORK/$arm; else m=$PREVIEW; fi
    out=$WORK/test/$name
    "$BIN/inkrec" math-recognize "$m/pairs" "$m/context" "$VOLUNTEER" test "$out" --candidates 5 --list 3 > "$out.log"
    "$BIN/inkrec" score-math "$out/references" "$out/hypotheses" > "$out/scores.tsv"
    "$BIN/inkrec" score-math "$out/references" "$out/hypotheses" --per-file > "$out/per-file.tsv"
  done
  echo "winner $arm"
  ;;
*)
  sed -n '2,17p' "$0"
  exit 1
  ;;
esac
