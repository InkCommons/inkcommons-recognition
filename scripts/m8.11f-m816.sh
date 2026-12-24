#!/usr/bin/env bash
# M8.11f follow-up: the rebuilt p-text prior against the M8.11c trigram with
# the frozen M8.16 reader, on the real dev halves of lists 4 and 5. Rules:
# eval/thresholds/m8.11f-m816.toml. Run from the repository root.
#
#   scripts/m8.11f-m816.sh prior    # rebuild p-text (permissive text, held-out filter)
#   scripts/m8.11f-m816.sh dev      # read both arms on the dev halves (after the rules merge)
#   scripts/m8.11f-m816.sh select   # apply the rules, write $WORK/selection.json
#
# FORMULAS (default data/generated/formulas) holds the canonical source files
# of data/formulas.toml. WORK (default models/m8.11f-m816) holds the prior and
# the results. READER the M8.16 models (pairs/ and context/), TRIGRAM the
# M8.11c prior, DEV4 and DEV5 the private dev corpora of `scripts/m8.12.sh
# dev-list`. Every input is checked against the hashes of the rules.
# Readings are single-threaded, at nice 19.
set -euo pipefail
RULES=eval/thresholds/m8.11f-m816.toml
FORMULAS=${FORMULAS:-data/generated/formulas}
WORK=${WORK:-models/m8.11f-m816}
READER=${READER:-models/m8.12/c1/9}
TRIGRAM=${TRIGRAM:-models/m8.11c/math-v1-train.prior.tsv}
DEV4=${DEV4:-$HOME/inkcommons-private/runs/m8.12/select/list4-dev/corpus}
DEV5=${DEV5:-$HOME/inkcommons-private/runs/m8.12/select/list5-dev/corpus}
BIN=${BIN:-target/release}
rule() { sed -n "s/^$1 = //p" $RULES | sed 's/ *#.*//' | tr -d '"'; }
list() { sed -n "s/^$1 = \[\(.*\)\].*/\1/p" $RULES | tr -d '",'; }
sha() { sha256sum "$1" | cut -d' ' -f1; }
check() { # file expected
  [ "$(sha "$1")" = "$2" ] || { echo "$1 differs from the rules" >&2; exit 1; }
}
source_sha() { # id: sha256 of a source in data/formulas.toml
  awk -v id="$1" '$1=="id" && $3=="\""id"\"" {f=1} f && $1=="sha256" {gsub(/"/,"",$3); print $3; exit}' data/formulas.toml
}

case ${1:-} in
prior)
  files=()
  for s in $(list sources); do
    check "$FORMULAS/$s.txt" "$(source_sha "$s")"
    files+=("$FORMULAS/$s.txt")
  done
  mkdir -p "$WORK"
  "$BIN/inkrec" formula-corpus "$WORK/permissive.txt" "${files[@]}"
  # held-out-check reads corpus index files: wrap the formulas, one per row.
  mkdir -p "$WORK/check/train"
  jq -R -c '{latex: [.]}' "$WORK/permissive.txt" > "$WORK/check/train/index.jsonl"
  "$BIN/inkrec" held-out-check --math "$WORK/check"
  rm -r "$WORK/check"
  for m in $(list min_counts); do
    "$BIN/inkrec" latex-prior "$WORK/p-text.tsv" "$(rule order)" "$m" "$WORK/permissive.txt" > "$WORK/p-text.log"
    if [ "$(stat -c %s "$WORK/p-text.tsv")" -le "$(rule max_bytes)" ]; then
      echo "min_count $m" >> "$WORK/p-text.log"; cat "$WORK/p-text.log"; exit 0
    fi
  done
  echo "p-text above $(rule max_bytes) bytes at every min count" >&2; exit 1
  ;;
dev)
  check "$WORK/p-text.tsv" "$(rule p_text_sha256)"
  check "$TRIGRAM" "$(rule trigram_sha256)"
  check "$READER/pairs/pairs.safetensors" "$(rule pairs_sha256)"
  check "$READER/context/context.safetensors" "$(rule context_sha256)"
  check "$DEV4/manifest.json" "$(rule list4_manifest_sha256)"
  check "$DEV5/manifest.json" "$(rule list5_manifest_sha256)"
  for d in "$DEV4" "$DEV5"; do
    [ -e "$d/test" ] && { echo "$d has a test split: refused" >&2; exit 1; }
  done
  w=$(rule weight)
  for arm in trigram p-text; do
    p=$TRIGRAM; [ $arm = p-text ] && p=$WORK/p-text.tsv
    r=$WORK/eval/$arm
    [ -e "$r/scores.tsv" ] && continue
    rm -rf "$r"; mkdir -p "$r/references" "$r/hypotheses"
    for l in 4 5; do
      d=DEV$l; out=$WORK/eval/$arm-l$l
      rm -rf "$out"
      nice -n 19 "$BIN/inkrec" math-recognize "$READER/pairs" "$READER/context" "${!d}" valid "$out" \
        --candidates "$(rule candidates)" --list "$l" --prior "$p" "$w" > "$out.log"
      for side in references hypotheses; do
        for f in "$out/$side"/*; do cp "$f" "$r/$side/l$l-$(basename "$f")"; done
      done
    done
    "$BIN/inkrec" score-math "$r/references" "$r/hypotheses" > "$r/scores.tsv"
  done
  ;;
select)
  get() { awk -v k="$2" '$1==k {print $2}' "$WORK/eval/$1/scores.tsv"; }
  {
    echo "{"
    echo "  \"rules\": \"$RULES\","
    echo "  \"p_text_sha256\": \"$(sha "$WORK/p-text.tsv")\","
    for arm in trigram p-text; do
      n=$(get $arm expressions)
      echo "  \"$arm\": {\"formulas\": $n, \"exact\": $(get $arm expression_rate), \"within_1\": $(get $arm within_1_error), \"within_2\": $(get $arm within_2_errors), \"structure\": $(get $arm structure_rate), \"symbol_classes_recall\": $(get $arm symbol_classes_recall), \"relation_classes_recall\": $(get $arm relation_classes_recall),"
      awk -v w2="$(get $arm within_2_errors)" -v sy="$(get $arm symbol_classes_recall)" -v re="$(get $arm relation_classes_recall)" \
        -v w1="$(get $arm within_1_error)" -v n="$n" \
        'BEGIN { printf "    \"S\": %.4f, \"within_1_count\": %d},\n", 100*(w2+sy+re)/3, int(w1*n+0.5) }'
    done
  } > "$WORK/selection.tmp"
  s() { sed -n "/\"$1\"/,/S/p" "$WORK/selection.tmp" | sed -n 's/.*"S": \([0-9.]*\).*/\1/p'; }
  c() { sed -n "/\"$1\"/,/S/p" "$WORK/selection.tmp" | sed -n 's/.*"within_1_count": \([0-9]*\).*/\1/p'; }
  adopted=$(awk -v sp="$(s p-text)" -v st="$(s trigram)" -v cp="$(c p-text)" -v ct="$(c trigram)" -v d="$(rule max_within1_drop)" \
    'BEGIN { print (sp > st && cp >= ct - d) ? "true" : "false" }')
  { cat "$WORK/selection.tmp"; echo "  \"adopted\": $adopted"; echo "}"; } > "$WORK/selection.json"
  rm "$WORK/selection.tmp"
  jq . "$WORK/selection.json"
  ;;
*)
  sed -n 2,15p "$0"; exit 1
  ;;
esac
