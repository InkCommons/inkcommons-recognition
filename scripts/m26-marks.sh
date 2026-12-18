#!/usr/bin/env bash
# M2.6 delayed-mark evaluation without retraining. See eval/reports/m2.6-delayed-marks.md.
# Usage: scripts/m26-marks.sh MODEL LM_DIR TABLET PLUCOLL SPLIT OUT
#   MODEL    model.safetensors with its .alphabet.txt sidecar
#   LM_DIR   directory with fr-4.lm, en-4.lm and their run.json
#   TABLET   M2.4c tablet corpus, PLUCOLL frozen PluColl NLUK v1 corpus
#   SPLIT    valid or test
# Writes one inkrec batch per corpus, stroke order and mark order under OUT,
# then OUT/summary.tsv and OUT/manifest.txt.
set -euo pipefail
[ $# -eq 6 ] || { sed -n 2,9p "$0" >&2; exit 2; }
model=$1 lm=$2 tablet=$3 plucoll=$4 split=$5 out=$6
cd "$(dirname "$0")/.."
cargo build --quiet --locked --release -p inkcommons-eval
inkrec=target/release/inkrec
mkdir -p "$out"
decoder=(--beam 4 --lm "$lm" 4 0.35 1.5 1.0)
{
  echo "commit $(git rev-parse HEAD)$(git diff --quiet || echo ' (modified)')"
  echo "split $split"
  echo "decoder ${decoder[*]}"
  sha256sum "$model" "${model%.safetensors}.alphabet.txt" "$lm"/fr-4.lm "$lm"/en-4.lm \
    "$tablet"/manifest.json "$plucoll"/manifest.json
} > "$out/manifest.txt"

run() { # name corpus [order flags...]
  local name=$1 corpus=$2
  shift 2
  for mode in off strokes split; do
    local dir="$out/$name/$mode"
    [ -e "$dir/run.json" ] && continue
    rm -rf "$dir"
    "$inkrec" batch "$model" "$corpus" "$split" "$dir" --mark-order "$mode" "$@" "${decoder[@]}"
  done
}
run tablet "$tablet"
run school "$tablet" --school-order
run plucoll "$plucoll"

printf 'corpus\tmode\tlanguage\tchar_errors\tchars\tcer\tword_errors\twords\twer\taccented_ok\taccented\tdotted_ok\tdotted\tt_ok\tt\tstripped\n' \
  > "$out/summary.tsv"
for name in tablet school plucoll; do
  for mode in off strokes split; do
    for dir in "$out/$name/$mode"/*/; do
      lang=$(basename "$dir")
      [ -f "$dir/refs.tsv" ] || continue
      strict=$("$inkrec" score "$dir/refs.tsv" "$dir/hyps.tsv" | awk -F'\t' '$2 == "strict"')
      "$inkrec" score-marks "$dir/refs.tsv" "$dir/hyps.tsv" > "$dir/marks.tsv"
      marks=$(awk -F'\t' '
        $1 == "accented" { a = $3 "\t" $2; s = $4 }
        $1 == "dotted" { d = $3 "\t" $2 }
        $1 == "t" { t = $3 "\t" $2 }
        END { print a "\t" d "\t" (t ? t : "0\t0") "\t" s }' "$dir/marks.tsv")
      echo "$strict" | awk -F'\t' -v c="$name" -v m="$mode" -v l="$lang" -v k="$marks" \
        'BEGIN { OFS = "\t" } { print c, m, l, $5, $6, $7, $8, $9, $10, k }' >> "$out/summary.tsv"
    done
  done
done
column -t -s $'\t' "$out/summary.tsv"
