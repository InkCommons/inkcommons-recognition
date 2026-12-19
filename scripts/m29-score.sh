#!/usr/bin/env bash
# M2.9 scoring. See eval/reports/m2.9-real-delayed-marks.md.
# Usage: scripts/m29-score.sh SPLIT OUT JOBS LM_DIR TABLET SPECIAL PLUCOLL NUMERIC ROBUST_DIR M29_DIR NAME=MODEL...
#   SPLIT       valid or test
#   OUT         new output directory
#   JOBS        parallel single-threaded inkrec workers
#   LM_DIR      directory with fr-4.lm, en-4.lm and their run.json (M2.4c LM)
#   NUMERIC     numeric evaluation corpus (data/texts-numeric-eval.toml)
#   ROBUST_DIR  the M2.8 broken, print and mouse corpora
#   M29_DIR     the M2.9 digits, accents and shapes corpora
#               (data/synth/m29/{digits,accents,shapes}.toml)
#   NAME        arm/seed label, MODEL a model.safetensors with its alphabet.
#               A model with features_version 2 is read as such.
# M2.8 views: scripts/m28-score.sh into OUT (prose/summary.tsv, numeric.tsv,
# robust.tsv). M2.9 views, with the preview decoder (beam 4, 4-gram LM,
# 0.35 / 1.5 / 1.0) and markOrder strokes, into OUT/m29.tsv:
#   digits   native (bars right after their digit) and school order
#   accents  native, after the letter and school order
#   shapes   native
# and the leading-character rate (inkrec score-first) of the numeric set and
# the native digits set into OUT/first.tsv.
set -euo pipefail
[ $# -ge 11 ] || { sed -n 2,21p "$0" >&2; exit 2; }
split=$1 out=$2 jobs=$3 lm=$4 tablet=$5 special=$6 plucoll=$7 numeric=$8 robust=$9 m29=${10}
shift 10
cd "$(dirname "$0")/.."
scripts/m28-score.sh "$split" "$out" "$jobs" "$lm" "$tablet" "$special" "$plucoll" "$numeric" "$robust" "$@"
inkrec=$PWD/target/release/inkrec
for v in digits accents shapes; do sha256sum "$m29/$v/manifest.json"; done > "$out/m29-manifest.txt"

views="digits:native digits:school accents:native accents:letter accents:school shapes:native"
run_m29() {
  local name=$1 model=$2 set=$3 order=$4 dir=$OUT/m29/$1/$3/$4 flag=""
  [ "$order" = school ] && flag=--school-order
  [ "$order" = letter ] && flag=--letter-order
  [ -e "$dir/run.json" ] && return 0
  rm -rf "$dir"
  mkdir -p "$(dirname "$dir")"
  # shellcheck disable=SC2086
  "$INKREC" batch "$model" "$M29/$set" "$SPLIT" "$dir" --mark-order strokes $flag \
    --beam 4 --lm "$LM" 4 0.35 1.5 1.0 > /dev/null || { echo "failed: $dir" >&2; return 1; }
}
export -f run_m29
export OUT="$out" SPLIT="$split" INKREC="$inkrec" M29="$m29" LM="$lm"
for pair in "$@"; do
  for view in $views; do echo "${pair%%=*} ${pair#*=} ${view%%:*} ${view##*:}"; done
done | xargs -P "$jobs" -L 1 bash -c 'run_m29 "$@"' _

groups="accented dotted capitals accented_capitals ligatures cedilla"
printf 'model\tset\torder\tlanguage\tchar_errors\tchars\tword_errors\twords' > "$out/m29.tsv"
for g in $groups; do printf '\t%s_ok\t%s' "$g" "$g" >> "$out/m29.tsv"; done
echo >> "$out/m29.tsv"
printf 'model\tset\tsamples\tfirst_wrong\n' > "$out/first.tsv"
for pair in "$@"; do
  name=${pair%%=*}
  for view in $views; do
    set=${view%%:*} order=${view##*:}
    for lang in fr en; do
      group=$out/m29/$name/$set/$order/$lang
      "$inkrec" score-marks "$group/refs.tsv" "$group/hyps.tsv" > "$group/marks.tsv"
      marks=$(awk -F'\t' -v groups="$groups" '
        { ok[$1] = $3; total[$1] = $2 }
        END { n = split(groups, g, " "); s = ""
              for (i = 1; i <= n; i++) s = s "\t" (ok[g[i]] + 0) "\t" (total[g[i]] + 0)
              print substr(s, 2) }' "$group/marks.tsv")
      "$inkrec" score "$group/refs.tsv" "$group/hyps.tsv" | awk -F'\t' -v m="$name" -v s="$set" \
        -v o="$order" -v l="$lang" -v k="$marks" 'BEGIN { OFS = "\t" }
        $2 == "strict" { print m, s, o, l, $5, $6, $8, $9, k }' >> "$out/m29.tsv"
    done
  done
  for pair2 in "numeric:$out/numeric/$name" "digits:$out/m29/$name/digits/native"; do
    set=${pair2%%:*} dir=${pair2#*:}
    "$inkrec" score-first "$dir/refs.tsv" "$dir/hyps.tsv" | tail -n 1 |
      awk -F'\t' -v m="$name" -v s="$set" 'BEGIN { OFS = "\t" } { print m, s, $1, $2 }' >> "$out/first.tsv"
  done
done
echo "$(($(wc -l < "$out/m29.tsv") - 1)) rows in $out/m29.tsv, $(($(wc -l < "$out/first.tsv") - 1)) in $out/first.tsv"
