#!/usr/bin/env bash
# M2.7b scoring. See eval/reports/m2.7b-retrain.md.
# Usage: scripts/m27b-score.sh SPLIT OUT JOBS LM_DIR TABLET SPECIAL PLUCOLL NUMERIC NAME=MODEL...
#   SPLIT    valid or test
#   OUT      new output directory
#   JOBS     parallel single-threaded inkrec workers
#   LM_DIR   directory with fr-4.lm, en-4.lm and their run.json (M2.4c LM)
#   NUMERIC  numeric evaluation corpus (data/texts-numeric-eval.toml, see
#            scripts/m27-baseline.sh)
#   NAME     arm/seed label, MODEL a model.safetensors with its alphabet
# Prose: scripts/m26b-score.sh into OUT/prose (tablet native, school and
# letter orders, special words, PluColl; markOrder off and strokes).
# Numeric: outputType auto, markOrder strokes, the preview decoder, scored
# per character class into OUT/numeric.tsv.
set -euo pipefail
[ $# -ge 9 ] || { sed -n 2,14p "$0" >&2; exit 2; }
split=$1 out=$2 jobs=$3 lm=$4 tablet=$5 special=$6 plucoll=$7 numeric=$8
shift 8
cd "$(dirname "$0")/.."
mkdir "$out"
scripts/m26b-score.sh "$split" "$out/prose" "$jobs" "$lm" "$tablet" "$special" "$plucoll" "$@"
inkrec=$PWD/target/release/inkrec
sha256sum "$numeric/manifest.json" > "$out/numeric-manifest.txt"

run_numeric() {
  local name=$1 model=$2 dir=$OUT/numeric/$1
  mkdir -p "$(dirname "$dir")"
  "$INKREC" batch "$model" "$NUMERIC" "$SPLIT" "$dir" --mark-order strokes --output-type auto \
    --beam 4 --lm "$LM" 4 0.35 1.5 1.0 > /dev/null || { echo "failed: $dir" >&2; return 1; }
}
export -f run_numeric
export OUT="$out" SPLIT="$split" INKREC="$inkrec" NUMERIC="$numeric" LM="$lm"
for pair in "$@"; do echo "${pair%%=*} ${pair#*=}"; done | xargs -P "$jobs" -L 1 bash -c 'run_numeric "$@"' _

printf 'model\tlanguage\tclass\terrors\tchars\tcer\n' > "$out/numeric.tsv"
for pair in "$@"; do
  name=${pair%%=*}
  for lang in all fr en; do
    group=$out/numeric/$name$([[ $lang == all ]] || echo "/$lang")
    "$inkrec" score-classes "$group/refs.tsv" "$group/hyps.tsv" | tail -n +2 |
      sed "s|^|$name\t$lang\t|" >> "$out/numeric.tsv"
  done
done
echo "$(($(wc -l < "$out/numeric.tsv") - 1)) rows in $out/numeric.tsv"
