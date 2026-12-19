#!/usr/bin/env bash
# M8.11c: LaTeX prior rescoring (eval/thresholds/m8.11c-rescoring.toml).
# Inference only, on the local host.
#
#   scripts/m8.11c.sh prior    # build the prior from math-v1 train, check its hash
#   scripts/m8.11c.sh dev      # read the real dev set (list v2) with every weight
#   scripts/m8.11c.sh select   # order the weights, check the synthetic guard, write selection.tsv
#
# WORK (default models/m8.11c) holds results, MODEL (default models/m8.11/a/7)
# the m8.11-math-preview pair and context models.
set -euo pipefail
export LC_ALL=C
WORK=${WORK:-models/m8.11c}
MODEL=${MODEL:-models/m8.11/a/7}
BIN=${BIN:-target/release}
G=data/generated
RULES=eval/thresholds/m8.11c-rescoring.toml
PRIOR=$WORK/math-v1-train.prior.tsv
WEIGHTS=$(sed -n 's/^weights = \[\(.*\)\]/\1/p' $RULES | tr -d ,)
VOLUNTEER=$G/inkcommons-volunteer-math

read_with() { # corpus split weight out [flags]
  local out=$4
  [ -e "$out/scores.tsv" ] && return 0
  rm -rf "$out"; mkdir -p "$(dirname "$out")"
  local prior=()
  [ "$3" != 0.0 ] && prior=(--prior "$PRIOR" "$3")
  "$BIN/inkrec" math-recognize "$MODEL/pairs" "$MODEL/context" "$1" "$2" "$out" --candidates 5 "${prior[@]}" "${@:5}" > "$out.log"
  "$BIN/inkrec" score-math "$out/references" "$out/hypotheses" > "$out/scores.tsv"
}
metric() { awk -v k="$2" -F'\t' '$1 == k { print $2 }' "$1/scores.tsv"; }

case ${1:-} in
prior)
  mkdir -p "$WORK"
  "$BIN/inkrec" math-prior $G/math-v1 train "$PRIOR"
  want=$(sed -n 's/^sha256 = "\(.*\)"/\1/p' $RULES)
  [ "$(sha256sum "$PRIOR" | cut -d' ' -f1)" = "$want" ] || { echo "prior hash differs from the rules" >&2; exit 1; }
  ;;
dev)
  for w in $WEIGHTS; do read_with "$VOLUNTEER" valid "$w" "$WORK/dev/$w" --list 2; done
  ;;
select)
  rows=$(for w in $WEIGHTS; do
    d=$WORK/dev/$w
    printf '%s\t%s\t%s\t%s\n' "$w" "$(metric "$d" within_2_errors)" "$(metric "$d" symbol_classes_recall)" "$(metric "$d" expression_rate)"
  done | sort -t$'\t' -k2,2gr -k3,3gr -k4,4gr -k1,1g)
  printf 'weight\twithin2\tsymbol_recall\texact\n%s\n' "$rows" > "$WORK/dev.tsv"
  read_with $G/math-v1 valid 0.0 "$WORK/v1/0.0"
  base=$(metric "$WORK/v1/0.0" expression_rate)
  chosen=
  while IFS=$'\t' read -r w _; do
    read_with $G/math-v1 valid "$w" "$WORK/v1/$w"
    v=$(metric "$WORK/v1/$w" expression_rate)
    if awk -v v="$v" -v b="$base" 'BEGIN { exit !(100 * (b - v) <= 1.0) }'; then chosen=$w; break; fi
  done <<< "$rows"
  b=$(awk -F'\t' '$1 == "0.0"' "$WORK/dev.tsv")
  c=$(awk -F'\t' -v w="$chosen" '$1 == w' "$WORK/dev.tsv")
  accepted=$(awk -F'\t' -v b="$b" -v c="$c" 'BEGIN { split(b, x); split(c, y)
    d = round(40 * y[2]) - round(40 * x[2]); r = 100 * (y[3] - x[3])
    print (d >= 2 || (d >= 0 && r >= 2.0)) ? "yes" : "no" } function round(v) { return int(v + 0.5) }')
  printf 'chosen\t%s\naccepted\t%s\nv1_exact_weight0\t%s\nv1_exact_chosen\t%s\n' "$chosen" "$accepted" "$base" "$(metric "$WORK/v1/$chosen" expression_rate)" > "$WORK/selection.tsv"
  cat "$WORK/dev.tsv" "$WORK/selection.tsv"
  ;;
*)
  sed -n '2,10p' "$0"
  exit 1
  ;;
esac
