#!/usr/bin/env bash
# M2.6b scoring. See eval/reports/m2.6b-retrain.md.
# Usage: scripts/m26b-score.sh SPLIT OUT JOBS LM_DIR TABLET SPECIAL PLUCOLL NAME=MODEL...
#   SPLIT    valid or test
#   OUT      output directory (one inkrec batch per model, corpus, order and mode)
#   JOBS     parallel inkrec workers
#   LM_DIR   directory with fr-4.lm, en-4.lm and their run.json
#   NAME     arm/seed label, MODEL a model.safetensors with its alphabet
# Orders: native, school (marks after the word) and letter (marks right after
# their letter, body resuming in a new stroke), all from truth spans. Modes:
# markOrder off and strokes. Validation scores the special corpus in native
# order only. Writes OUT/summary.tsv and OUT/manifest.txt.
set -euo pipefail
[ $# -ge 8 ] || { sed -n 2,12p "$0" >&2; exit 2; }
split=$1 out=$2 jobs=$3 lm=$4 tablet=$5 special=$6 plucoll=$7
shift 7
cd "$(dirname "$0")/.."
cargo build --quiet --locked --release -p inkcommons-eval
inkrec=$PWD/target/release/inkrec
mkdir -p "$out"
decoder="--beam 4 --lm $lm 4 0.35 1.5 1.0"
{
  echo "commit $(git rev-parse HEAD)$(git diff --quiet || echo ' (modified)')"
  echo "split $split"
  echo "decoder $decoder"
  sha256sum "$lm"/fr-4.lm "$lm"/en-4.lm "$tablet"/manifest.json "$special"/manifest.json \
    "$plucoll"/manifest.json
  for pair in "$@"; do
    echo "model ${pair%%=*} $(sha256sum < "${pair#*=}" | cut -d' ' -f1)"
  done
} > "$out/manifest.txt"

tasks=$(mktemp)
for pair in "$@"; do
  name=${pair%%=*} model=${pair#*=}
  for mode in off strokes; do
    for order in native school letter; do
      flag=-
      [ "$order" = school ] && flag=--school-order
      [ "$order" = letter ] && flag=--letter-order
      echo "$name $model tablet $tablet $order $mode $flag"
      if [ "$split" = test ] || [ "$order" = native ]; then
        echo "$name $model special $special $order $mode $flag"
      fi
    done
    echo "$name $model plucoll $plucoll native $mode -"
  done
done > "$tasks"
run_one() {
  local name=$1 model=$2 corpus=$3 path=$4 order=$5 mode=$6 flag=$7
  [ "$flag" = - ] && flag=""
  local dir=$OUT/$name/$corpus-$order/$mode
  [ -e "$dir/run.json" ] && return 0
  rm -rf "$dir"
  mkdir -p "$(dirname "$dir")"
  # shellcheck disable=SC2086
  "$INKREC" batch "$model" "$path" "$SPLIT" "$dir" --mark-order "$mode" $flag $DECODER > /dev/null ||
    { echo "failed: $dir" >&2; return 1; }
}
export -f run_one
export OUT="$out" SPLIT="$split" INKREC="$inkrec" DECODER="$decoder"
xargs -P "$jobs" -L 1 bash -c 'run_one "$@"' _ < "$tasks"
rm "$tasks"

printf 'model\tcorpus\torder\tmode\tlanguage\tchar_errors\tchars\tword_errors\twords' > "$out/summary.tsv"
groups="accented dotted capitals accented_capitals ligatures cedilla"
for g in $groups; do printf '\t%s_ok\t%s' "$g" "$g" >> "$out/summary.tsv"; done
echo >> "$out/summary.tsv"
for pair in "$@"; do
  name=${pair%%=*}
  for dir in "$out/$name"/*/*/*/; do
    [ -f "$dir/refs.tsv" ] || continue
    lang=$(basename "$dir") mode=$(basename "$(dirname "$dir")")
    co=$(basename "$(dirname "$(dirname "$dir")")")
    strict=$("$inkrec" score "$dir/refs.tsv" "$dir/hyps.tsv" | awk -F'\t' '$2 == "strict"')
    "$inkrec" score-marks "$dir/refs.tsv" "$dir/hyps.tsv" > "$dir/marks.tsv"
    marks=$(awk -F'\t' -v groups="$groups" '
      { ok[$1] = $3; total[$1] = $2 }
      END { n = split(groups, g, " "); s = ""
            for (i = 1; i <= n; i++) s = s "\t" (ok[g[i]] + 0) "\t" (total[g[i]] + 0)
            print substr(s, 2) }' "$dir/marks.tsv")
    echo "$strict" | awk -F'\t' -v m="$name" -v c="${co%-*}" -v o="${co##*-}" -v d="$mode" \
      -v l="$lang" -v k="$marks" 'BEGIN { OFS = "\t" } { print m, c, o, d, l, $5, $6, $8, $9, k }' \
      >> "$out/summary.tsv"
  done
done
echo "$(($(wc -l < "$out/summary.tsv") - 1)) rows in $out/summary.tsv"
