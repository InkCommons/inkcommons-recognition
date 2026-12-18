#!/usr/bin/env bash
# M2.7g per-type LM: read one model with each configuration of
# ml/scripts/m27g_select.jl in the inline-math and alphanumeric types, and
# without an LM in number, then score per view.
# See eval/reports/m2.7g-per-type-lm.md.
# Usage: scripts/m27g-tune.sh SPLIT OUT JOBS MODEL MATH_LM_DIR CORPUS
#   SPLIT        valid (selection) or test (after the choice is frozen)
#   OUT          new output directory
#   JOBS         parallel single-threaded inkrec workers (at most 4)
#   MATH_LM_DIR  math-4.lm and math-5.lm (inkrec build-lm --merge math)
#   CORPUS       fresh numeric evaluation corpus (data/texts-numeric-eval.toml, new seed)
# Every read uses markOrder strokes and beam 16, the wrapper default for
# these types. Configurations:
#   a              no LM (current)
#   c-oO-w0.2      maths LM of order O at weight 0.2, its own n-grams for every scalar
#   d-oO-cb0.5     maths LM of order O at weight 0.35 with character bonus 0.5
# number is read with (a) only: the per-type rule keeps it without an LM.
# Views of the corpus split (prompts the type can write):
#   expr    inline-math prompts with an operator or relation, read as inline-math
#   math    every inline-math prompt, read as inline-math
#   alnum   every alphanumeric prompt, read as alphanumeric
#   number  number-only prompts (as in M2.7), read as number
# Writes OUT/views.tsv (config, view, class, errors, chars) and OUT/manifest.txt.
set -euo pipefail
[ $# = 6 ] || { sed -n 2,23p "$0" >&2; exit 2; }
split=$1 out=$2 jobs=$3 model=$4 math=$5 corpus=$6
(( jobs <= 4 )) || { echo "use at most 4 jobs" >&2; exit 2; }
cd "$(dirname "$0")/.."
cargo build --quiet --locked --release -p inkcommons-eval
inkrec=$PWD/target/release/inkrec

configs() {
  echo "a"
  for o in 4 5; do
    echo "c-o$o-w0.2 --symbol-lm $math/math-$o.lm $o 0.2 0 0 plain"
    echo "d-o$o-cb0.5 --symbol-lm $math/math-$o.lm $o 0.35 0 0.5 plain"
  done
}
mkdir "$out"
{
  echo "commit $(git rev-parse HEAD)$(git diff --quiet || echo ' (modified)')"
  echo "split $split"
  sha256sum "$model" "$math"/math-{4,5}.lm "$corpus"/manifest.json
} > "$out/manifest.txt"

tasks=$(mktemp)
{
  echo "a number"
  configs | while read -r name flags; do
    for type in inline-math alphanumeric; do echo "$name $type${flags:+ $flags}"; done
  done
} > "$tasks"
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
score() {
  "$inkrec" score-classes "$out/refs-$2.tsv" "$out/$1/$3/hyps.tsv" | tail -n +2 |
    cut -f1-3 | sed "s|^|$1\t$2\t|" >> "$out/views.tsv"
}
score a number number
configs | while read -r name _; do
  for pair in expr:inline-math math:inline-math alnum:alphanumeric; do
    score "$name" "${pair%%:*}" "${pair#*:}"
  done
done
wc -l "$out"/refs-*.tsv
echo "wrote $out/views.tsv"
