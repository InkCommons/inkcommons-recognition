#!/usr/bin/env bash
# M2.7f language models for output types without words. Read one model with
# each configuration of ml/scripts/m27f_select.jl in the inline-math,
# alphanumeric and number types, and score per view.
# See eval/reports/m2.7f-inline-math-prior.md.
# Usage: scripts/m27f-tune.sh SPLIT OUT JOBS MODEL PROSE_LM_DIR MATH_LM_DIR CORPUS
#   SPLIT         valid (tuning) or test (after the choice is frozen)
#   OUT           new output directory
#   JOBS          parallel single-threaded inkrec workers (at most 4)
#   PROSE_LM_DIR  fr-4.lm and en-4.lm with their run.json (preview LM)
#   MATH_LM_DIR   math-4.lm, math-5.lm, math-6.lm (inkrec build-lm --merge math)
#   CORPUS        numeric evaluation corpus (data/texts-numeric-eval.toml)
# Every read uses markOrder strokes and beam 16, the wrapper default for
# these types. Configurations:
#   a              no LM (current)
#   b              prose LM, order 4, weight 0.35, bonuses 1.5 / 1.0, numeric class (as auto)
#   c-oO-wW        math LM of order O at weight W, its own n-grams for every scalar
#   d-oO-wbB / -cbB  c at weight 0.35 with a word or character bonus
# Views of the corpus split (prompts the type can write):
#   expr  inline-math prompts with an operator or relation, read as inline-math
#   math  every inline-math prompt, read as inline-math
#   alnum every alphanumeric prompt, read as alphanumeric
#   number  number-only prompts (as in M2.7), read as number
# Writes OUT/views.tsv (config, view, class, errors, chars) and OUT/manifest.txt.
set -euo pipefail
[ $# = 7 ] || { sed -n 2,25p "$0" >&2; exit 2; }
split=$1 out=$2 jobs=$3 model=$4 prose=$5 math=$6 corpus=$7
(( jobs <= 4 )) || { echo "use at most 4 jobs" >&2; exit 2; }
cd "$(dirname "$0")/.."
cargo build --quiet --locked --release -p inkcommons-eval
inkrec=$PWD/target/release/inkrec

configs() {
  echo "a"
  echo "b --symbol-lm prose:$prose 4 0.35 1.5 1.0 class"
  for o in 4 5 6; do
    for w in 0.2 0.35 0.5; do echo "c-o$o-w$w --symbol-lm $math/math-$o.lm $o $w 0 0 plain"; done
    echo "d-o$o-wb0.5 --symbol-lm $math/math-$o.lm $o 0.35 0.5 0 plain"
    echo "d-o$o-cb0.5 --symbol-lm $math/math-$o.lm $o 0.35 0 0.5 plain"
  done
}
mkdir "$out"
{
  echo "commit $(git rev-parse HEAD)$(git diff --quiet || echo ' (modified)')"
  echo "split $split"
  sha256sum "$model" "$prose"/fr-4.lm "$prose"/en-4.lm "$math"/math-{4,5,6}.lm "$corpus"/manifest.json
} > "$out/manifest.txt"

tasks=$(mktemp)
configs | while read -r name flags; do
  for type in inline-math alphanumeric number; do echo "$name $type${flags:+ $flags}"; done
done > "$tasks"
run_one() {
  local name=$1 type=$2
  shift 2
  local dir=$OUT/$name/$type
  mkdir -p "$(dirname "$dir")"
  "$INKREC" batch "$MODEL" "$CORPUS" "$SPLIT" "$dir" --mark-order strokes --output-type "$type" \
    "$@" --beam 16 > /dev/null || { echo "failed: $dir" >&2; return 1; }
}
export -f run_one
export OUT="$out" SPLIT="$split" INKREC="$inkrec" MODEL="$model" CORPUS="$corpus"
xargs -P "$jobs" -L 1 bash -c 'run_one "$@"' _ < "$tasks"
rm "$tasks"

# View references, from the refs of any read (they do not depend on the decoder).
refs=$out/a/inline-math/refs.tsv
math_chars='[A-Za-z0-9 +\-−×÷*·=≠<>⩽⩾≤≥±()\[\]/^,.%°²³µ€'"'"']+$'
grep -P "^\d+\t$math_chars" "$refs" > "$out/refs-math.tsv" || true
grep -P '\t.*[+−×÷*·=≠<>⩽⩾≤≥±^]' "$out/refs-math.tsv" > "$out/refs-expr.tsv" || true
grep -P '^\d+\t[A-Za-z0-9 \-/.]+$' "$refs" > "$out/refs-alnum.tsv" || true
grep -P '^\d+\t[0-9 ,.+-]+$' "$refs" > "$out/refs-number.tsv" || true
printf 'config\tview\tclass\terrors\tchars\n' > "$out/views.tsv"
configs | while read -r name _; do
  for pair in expr:inline-math math:inline-math alnum:alphanumeric number:number; do
    view=${pair%%:*} type=${pair#*:}
    "$inkrec" score-classes "$out/refs-$view.tsv" "$out/$name/$type/hyps.tsv" | tail -n +2 |
      cut -f1-3 | sed "s|^|$name\t$view\t|" >> "$out/views.tsv"
  done
done
wc -l "$out"/refs-*.tsv
echo "wrote $out/views.tsv"
