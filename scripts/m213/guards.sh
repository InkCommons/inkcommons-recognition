#!/usr/bin/env bash
# M2.13 synthetic guards ([dev] guard_views and [acceptance] item 5 of
# eval/thresholds/m2.13-lines.toml), read with the rule's [decoder]. Only the
# views the rule uses, in the formats of scripts/m29-score.sh so that
# ml/scripts/m29_select.jl read_scores reads them. Synthetic ink only: no
# PluColl view is read here (NLUK v1 valid session 1 is read with the dev
# views, on the maintainer's machine).
#
#   scripts/m213/guards.sh SPLIT OUT JOBS "DECODER" TABLET SPECIAL NUMERIC ROBUST_DIR M29_DIR NAME=MODEL...
#
#   SPLIT     valid or test
#   OUT       new output directory
#   JOBS      parallel single-threaded inkrec workers
#   DECODER   decoding flags without --mark-order, for example
#             "--tta 3 --beam 4 --lm models/m24c/lm 4 0.6 1.5 1.0"
#   TABLET    the M2.4c tablet corpus; SPECIAL the M2.6b special words;
#             NUMERIC the M2.8 numeric evaluation corpus; ROBUST_DIR the M2.8
#             broken, print and mouse corpora; M29_DIR the M2.9 digits,
#             accents and shapes corpora
#   NAME      label/seed, MODEL a model.safetensors with its alphabet
#
# Views, all with markOrder strokes:
#   prose/summary.tsv  tablet native and special native (fr, en)
#   numeric.tsv        numeric, outputType auto, per character class
#   robust.tsv         broken, print and mouse
#   m29.tsv            digits native and school, accents native, letter and
#                      school, shapes native
#   first.tsv          leading character of the numeric and native digits sets
set -euo pipefail
[ $# -ge 10 ] || { sed -n 2,28p "$0" >&2; exit 2; }
split=$1 out=$2 jobs=$3 decoder=$4 tablet=$5 special=$6 numeric=$7 robust=$8 m29=$9
shift 9
[[ $split == valid || $split == test ]] || { echo "SPLIT is valid or test" >&2; exit 2; }
[[ $decoder != *--mark-order* ]] || { echo "DECODER without --mark-order" >&2; exit 2; }
cd "$(dirname "$0")/../.."
inkrec=$PWD/target/release/inkrec
[ -x "$inkrec" ] || { echo "build inkrec first" >&2; exit 1; }
mkdir "$out"
{
  echo "commit $(git rev-parse HEAD)$(git diff --quiet || echo ' (modified)')"
  echo "split $split"
  echo "decoder $decoder"
  for c in "$tablet" "$special" "$numeric" "$robust"/{broken,print,mouse} "$m29"/{digits,accents,shapes}; do
    sha256sum "$c/manifest.json"
  done
  for pair in "$@"; do echo "model ${pair%%=*} $(sha256sum < "${pair#*=}" | cut -d' ' -f1)"; done
} > "$out/manifest.txt"

# One reading: NAME MODEL CORPUS DIR [FLAGS...]; kept when finished.
one() {
  local name=$1 model=$2 corpus=$3 dir=$OUT/$4
  shift 4
  [ -e "$dir/run.json" ] && return 0
  rm -rf "$dir"
  mkdir -p "$(dirname "$dir")"
  # shellcheck disable=SC2086
  "$INKREC" batch "$model" "$corpus" "$SPLIT" "$dir" --mark-order strokes "$@" $DECODER > /dev/null ||
    { echo "failed: $dir" >&2; return 1; }
}
export -f one
export OUT="$out" SPLIT="$split" INKREC="$inkrec" DECODER="$decoder"
for pair in "$@"; do
  n=${pair%%=*} m=${pair#*=}
  echo "$n $m $tablet prose/$n/tablet-native/strokes"
  echo "$n $m $special prose/$n/special-native/strokes"
  echo "$n $m $numeric numeric/$n --output-type auto"
  for v in broken print mouse; do echo "$n $m $robust/$v robust/$n/$v/strokes"; done
  echo "$n $m $m29/digits m29/$n/digits/native"
  echo "$n $m $m29/digits m29/$n/digits/school --school-order"
  echo "$n $m $m29/accents m29/$n/accents/native"
  echo "$n $m $m29/accents m29/$n/accents/letter --letter-order"
  echo "$n $m $m29/accents m29/$n/accents/school --school-order"
  echo "$n $m $m29/shapes m29/$n/shapes/native"
done | xargs -P "$jobs" -L 1 bash -c 'one "$@"' _

groups="accented dotted capitals accented_capitals ligatures cedilla"
header() { printf '%s' "$1"; for g in $groups; do printf '\t%s_ok\t%s' "$g" "$g"; done; echo; }
marks() { # DIR -> the ok and total counts of each mark group
  "$inkrec" score-marks "$1/refs.tsv" "$1/hyps.tsv" > "$1/marks.tsv"
  awk -F'\t' -v groups="$groups" '{ ok[$1] = $3; total[$1] = $2 }
    END { n = split(groups, g, " "); s = ""; for (i = 1; i <= n; i++) s = s "\t" (ok[g[i]] + 0) "\t" (total[g[i]] + 0)
          print substr(s, 2) }' "$1/marks.tsv"
}
strict() { # DIR -> char errors, chars, word errors, words
  "$inkrec" score "$1/refs.tsv" "$1/hyps.tsv" | awk -F'\t' 'BEGIN { OFS = "\t" } $2 == "strict" { print $5, $6, $8, $9 }'
}
header $'model\tcorpus\torder\tmode\tlanguage\tchar_errors\tchars\tword_errors\twords' > "$out/prose/summary.tsv"
header $'model\tset\torder\tlanguage\tchar_errors\tchars\tword_errors\twords' > "$out/m29.tsv"
printf 'model\tvariant\tmode\tlanguage\tchar_errors\tchars\tword_errors\twords\n' > "$out/robust.tsv"
printf 'model\tlanguage\tclass\terrors\tchars\tcer\n' > "$out/numeric.tsv"
printf 'model\tset\tsamples\tfirst_wrong\n' > "$out/first.tsv"
for pair in "$@"; do
  n=${pair%%=*}
  for lang in fr en; do
    for c in tablet special; do
      d=$out/prose/$n/$c-native/strokes/$lang
      printf '%s\t%s\tnative\tstrokes\t%s\t%s\t%s\n' "$n" "$c" "$lang" "$(strict "$d")" "$(marks "$d")" >> "$out/prose/summary.tsv"
    done
    for v in broken print mouse; do
      printf '%s\t%s\tstrokes\t%s\t%s\n' "$n" "$v" "$lang" "$(strict "$out/robust/$n/$v/strokes/$lang")" >> "$out/robust.tsv"
    done
    for view in digits:native digits:school accents:native accents:letter accents:school shapes:native; do
      d=$out/m29/$n/${view%%:*}/${view##*:}/$lang
      printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$n" "${view%%:*}" "${view##*:}" "$lang" "$(strict "$d")" "$(marks "$d")" >> "$out/m29.tsv"
    done
  done
  for lang in all fr en; do
    group=$out/numeric/$n$([[ $lang == all ]] || echo "/$lang")
    "$inkrec" score-classes "$group/refs.tsv" "$group/hyps.tsv" | tail -n +2 | sed "s|^|$n\t$lang\t|" >> "$out/numeric.tsv"
  done
  for set_dir in "numeric:$out/numeric/$n" "digits:$out/m29/$n/digits/native"; do
    "$inkrec" score-first "${set_dir#*:}/refs.tsv" "${set_dir#*:}/hyps.tsv" | tail -n 1 |
      awk -F'\t' -v m="$n" -v s="${set_dir%%:*}" 'BEGIN { OFS = "\t" } { print m, s, $1, $2 }' >> "$out/first.tsv"
  done
done
echo "$(($(wc -l < "$out/prose/summary.tsv") - 1)) prose, $(($(wc -l < "$out/m29.tsv") - 1)) m29, $(($(wc -l < "$out/robust.tsv") - 1)) robust rows in $out"
