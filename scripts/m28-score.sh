#!/usr/bin/env bash
# M2.8 scoring. See eval/reports/m2.8-robustness.md.
# Usage: scripts/m28-score.sh SPLIT OUT JOBS LM_DIR TABLET SPECIAL PLUCOLL NUMERIC ROBUST_DIR NAME=MODEL...
#   SPLIT       valid or test
#   OUT         new output directory
#   JOBS        parallel single-threaded inkrec workers
#   LM_DIR      directory with fr-4.lm, en-4.lm and their run.json (M2.4c LM)
#   NUMERIC     numeric evaluation corpus (data/texts-numeric-eval.toml)
#   ROBUST_DIR  directory with the broken, print and mouse corpora
#               (data/synth/m28/{broken,print,mouse}.toml)
#   NAME        arm/seed label, MODEL a model.safetensors with its alphabet
# Prose and numeric: scripts/m27b-score.sh into OUT (prose/summary.tsv,
# numeric.tsv). Robustness: the preview decoder (beam 4, 4-gram LM, 0.35 /
# 1.5 / 1.0), markOrder strokes and off, into OUT/robust.tsv.
set -euo pipefail
[ $# -ge 10 ] || { sed -n 2,15p "$0" >&2; exit 2; }
split=$1 out=$2 jobs=$3 lm=$4 tablet=$5 special=$6 plucoll=$7 numeric=$8 robust=$9
shift 9
cd "$(dirname "$0")/.."
scripts/m27b-score.sh "$split" "$out" "$jobs" "$lm" "$tablet" "$special" "$plucoll" "$numeric" "$@"
inkrec=$PWD/target/release/inkrec
variants="broken print mouse"
for v in $variants; do sha256sum "$robust/$v/manifest.json"; done > "$out/robust-manifest.txt"

run_robust() {
  local name=$1 model=$2 variant=$3 mode=$4 dir=$OUT/robust/$1/$3/$4
  [ -e "$dir/run.json" ] && return 0
  rm -rf "$dir"
  mkdir -p "$(dirname "$dir")"
  "$INKREC" batch "$model" "$ROBUST/$variant" "$SPLIT" "$dir" --mark-order "$mode" \
    --beam 4 --lm "$LM" 4 0.35 1.5 1.0 > /dev/null || { echo "failed: $dir" >&2; return 1; }
}
export -f run_robust
export OUT="$out" SPLIT="$split" INKREC="$inkrec" ROBUST="$robust" LM="$lm"
for pair in "$@"; do
  for v in $variants; do
    for mode in strokes off; do echo "${pair%%=*} ${pair#*=} $v $mode"; done
  done
done | xargs -P "$jobs" -L 1 bash -c 'run_robust "$@"' _

printf 'model\tvariant\tmode\tlanguage\tchar_errors\tchars\tword_errors\twords\n' > "$out/robust.tsv"
for pair in "$@"; do
  name=${pair%%=*}
  for v in $variants; do
    for mode in strokes off; do
      for lang in fr en; do
        group=$out/robust/$name/$v/$mode/$lang
        "$inkrec" score "$group/refs.tsv" "$group/hyps.tsv" | awk -F'\t' -v m="$name" -v v="$v" \
          -v d="$mode" -v l="$lang" 'BEGIN { OFS = "\t" } $2 == "strict" { print m, v, d, l, $5, $6, $8, $9 }' \
          >> "$out/robust.tsv"
      done
    done
  done
done
echo "$(($(wc -l < "$out/robust.tsv") - 1)) rows in $out/robust.tsv"
