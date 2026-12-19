#!/usr/bin/env bash
# M8.11d: validate, select and test the arms of eval/thresholds/m8.11d-real.toml.
# Run from the repository root after building the release binary inkrec.
#
#   (local, private)              # align, augment, features: scripts/m811d/README.md
#   (remote)                      # fine-tuning: scripts/m811d/ (README)
#   scripts/m8.11d.sh inputs      # check the fetched models, V1, dev set and prior
#   scripts/m8.11d.sh baseline    # link the M8.11 arm A models as the baseline arm
#   scripts/m8.11d.sh validate    # V1 (synthetic, end to end, without the prior)
#   scripts/m8.11d.sh dev         # real dev set V4 (volunteer maths `valid`, list v2), with the prior
#   scripts/m8.11d.sh select      # apply the rules, write $WORK/selection.json
#   scripts/m8.11d.sh test [ZIP]  # once, when asked: list v3 with the winner and the M8.11 preview
#
# WORK (default models/m8.11d) holds models and results, M811 (default
# models/m8.11) the M8.11 models, PRIOR (default
# models/m8.11c/math-v1-train.prior.tsv) the M8.11c LaTeX prior, checked
# against the hash of the rules.
set -euo pipefail
WORK=${WORK:-models/m8.11d}
M811=${M811:-models/m8.11}
PRIOR=${PRIOR:-models/m8.11c/math-v1-train.prior.tsv}
BIN=${BIN:-target/release}
G=data/generated
RULES=eval/thresholds/m8.11d-real.toml
SEEDS=(7 8 9)
TRAINED=(f00 r05 r15 r30)
ARMS=(baseline "${TRAINED[@]}")
VOLUNTEER=$G/inkcommons-volunteer-math
PREVIEW=$M811/a/7
WEIGHT=$(sed -n 's/^prior_weight = //p' $RULES)

check_prior() {
  local want; want=$(sed -n 's/^prior_sha256 = "\(.*\)"/\1/p' $RULES)
  [ "$(sha256sum "$PRIOR" | cut -d' ' -f1)" = "$want" ] || { echo "$PRIOR differs from the rules" >&2; exit 1; }
}

read_set() { # arm seed corpus split name [flags]
  local m=$WORK/$1/$2 out=$WORK/$1/$2/eval/$5
  [ -e "$out/scores.tsv" ] && return 0
  rm -rf "$out"
  mkdir -p "$(dirname "$out")"
  "$BIN/inkrec" math-recognize "$m/pairs" "$m/context" "$3" "$4" "$out" --candidates 5 "${@:6}" > "$out.log"
  "$BIN/inkrec" score-math "$out/references" "$out/hypotheses" > "$out/scores.tsv"
}

case ${1:-} in
inputs)
  [ -e $G/math-v1/valid/index.jsonl ] || { echo "missing $G/math-v1/valid" >&2; exit 1; }
  [ -e "$VOLUNTEER/valid/index.jsonl" ] || { echo "no dev (valid) split in $VOLUNTEER" >&2; exit 1; }
  check_prior
  for a in "${TRAINED[@]}"; do
    for s in "${SEEDS[@]}"; do
      for k in pairs context; do
        [ -e "$WORK/$a/$s/$k/$k.safetensors" ] || { echo "missing $WORK/$a/$s/$k: fetch it first" >&2; exit 1; }
      done
    done
  done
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
    done
  done
  ;;
dev)
  # Real dev set: list v2, the `valid` split of the volunteer maths corpus,
  # read with the prior as on the site. Lists 1 and 3 are never read here.
  check_prior
  for a in "${ARMS[@]}"; do
    for s in "${SEEDS[@]}"; do
      read_set "$a" "$s" "$VOLUNTEER" valid v4 --list 2 --prior "$PRIOR" "$WEIGHT"
    done
  done
  ;;
select)
  julia --project=ml ml/scripts/m8_11d_select.jl "$RULES" "$WORK" "$WORK/selection.json"
  ;;
test)
  # List v3 is read once, only when the maintainer has captured it and asks
  # for it. A second run refuses. List v1 is never read.
  [ -e "$WORK/test" ] && { echo "$WORK/test exists: the test set was already read" >&2; exit 1; }
  [ -e "$WORK/selection.json" ] || { echo "run select first" >&2; exit 1; }
  check_prior
  [ -n "${2:-}" ] && scripts/add-math-capture.sh "$2"
  grep -q '"prompt": *"t[0-9]' "$VOLUNTEER/test/index.jsonl" 2>/dev/null ||
    { echo "no list v3 formula in $VOLUNTEER/test" >&2; exit 1; }
  arm=$(julia --project=ml -e 'import JSON; s = JSON.parsefile(ARGS[1]); print(s["winner"], "/", s["seed"])' "$WORK/selection.json")
  mkdir -p "$WORK/test"
  for name in winner preview; do
    if [ $name = winner ]; then m=$WORK/$arm; else m=$PREVIEW; fi
    out=$WORK/test/$name
    "$BIN/inkrec" math-recognize "$m/pairs" "$m/context" "$VOLUNTEER" test "$out" --candidates 5 --list 3 \
      --prior "$PRIOR" "$WEIGHT" > "$out.log"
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
