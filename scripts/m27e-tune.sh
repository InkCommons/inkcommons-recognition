#!/usr/bin/env bash
# M2.7e numeric decoding: read one model with each decoder configuration of
# ml/scripts/m27e_select.jl on the numeric evaluation corpus and on prose
# views, and score them. See eval/reports/m2.7e-generator-decoding.md.
# Usage: scripts/m27e-tune.sh SPLIT OUT JOBS MODEL LM_DIR NUMERIC TABLET SPECIAL PLUCOLL
#   SPLIT    valid (tuning) or test (after the choice is frozen)
#   OUT      new output directory
#   JOBS     parallel single-threaded inkrec workers (at most 4)
#   NUMERIC  numeric evaluation corpus (data/texts-numeric-eval.toml)
# All reads use outputType auto, markOrder strokes and beam 4. Configurations
# lm:VALUE add the preview LM (order 4, weight 0.35, word bonus 1.5, char
# bonus 1.0) with --numeric-log-prob VALUE; nolm reads without the LM.
# Writes OUT/numeric.tsv (per character class) and OUT/prose.tsv (strict CER).
set -euo pipefail
[ $# = 9 ] || { sed -n 2,13p "$0" >&2; exit 2; }
split=$1 out=$2 jobs=$3 model=$4 lm=$5 numeric=$6 tablet=$7 special=$8 plucoll=$9
(( jobs <= 4 )) || { echo "use at most 4 jobs" >&2; exit 2; }
cd "$(dirname "$0")/.."
cargo build --quiet --locked --release -p inkcommons-eval
inkrec=$PWD/target/release/inkrec
configs="lm:-0.5 lm:-1 lm:-1.5 lm:-2.302585092994046 lm:-3 lm:-4 lm:-6 nolm"
mkdir "$out"
{
  echo "commit $(git rev-parse HEAD)$(git diff --quiet || echo ' (modified)')"
  echo "split $split"
  sha256sum "$model" "$lm"/fr-4.lm "$lm"/en-4.lm "$numeric"/manifest.json "$tablet"/manifest.json \
    "$special"/manifest.json "$plucoll"/manifest.json
} > "$out/manifest.txt"

tasks=$(mktemp)
for config in $configs; do
  for corpus in "numeric $numeric" "tablet $tablet" "special $special" "plucoll $plucoll"; do
    echo "$config $corpus"
  done
done > "$tasks"
run_one() {
  local config=$1 name=$2 path=$3 flags=(--beam 4)
  local dir=$OUT/$config/$name
  if [ "$config" != nolm ]; then
    flags=(--numeric-log-prob "${config#lm:}" --beam 4 --lm "$LM" 4 0.35 1.5 1.0)
  fi
  mkdir -p "$(dirname "$dir")"
  "$INKREC" batch "$MODEL" "$path" "$SPLIT" "$dir" --mark-order strokes --output-type auto \
    "${flags[@]}" > /dev/null || { echo "failed: $dir" >&2; return 1; }
}
export -f run_one
export OUT="$out" SPLIT="$split" INKREC="$inkrec" MODEL="$model" LM="$lm"
xargs -P "$jobs" -L 1 bash -c 'run_one "$@"' _ < "$tasks"
rm "$tasks"

printf 'config\tlanguage\tclass\terrors\tchars\tcer\n' > "$out/numeric.tsv"
printf 'config\tcorpus\tlanguage\tchar_errors\tchars\n' > "$out/prose.tsv"
for config in $configs; do
  for lang in all fr en; do
    group=$out/$config/numeric$([[ $lang == all ]] || echo "/$lang")
    "$inkrec" score-classes "$group/refs.tsv" "$group/hyps.tsv" | tail -n +2 |
      sed "s|^|$config\t$lang\t|" >> "$out/numeric.tsv"
  done
  for corpus in tablet special plucoll; do
    for dir in "$out/$config/$corpus"/*/; do
      lang=$(basename "$dir")
      "$inkrec" score "$dir/refs.tsv" "$dir/hyps.tsv" |
        awk -F'\t' -v c="$config" -v k="$corpus" -v l="$lang" 'BEGIN { OFS = "\t" }
          $2 == "strict" { print c, k, l, $5, $6 }' >> "$out/prose.tsv"
    done
  done
done
echo "wrote $out/numeric.tsv and $out/prose.tsv"
