#!/usr/bin/env bash
# M8.11d: validate, select and test the arms of eval/thresholds/m8.11d-real.toml.
# Run from the repository root after building the release binary inkrec.
#
#   (local, private)              # align, augment, features: scripts/m811d/README.md
#   (remote)                      # fine-tuning: scripts/m811d/ (README)
#   scripts/m8.11d.sh inputs      # check the fetched models, V1, dev set and prior
#   scripts/m8.11d.sh baseline    # link the M8.11 arm A models as the baseline arm
#   scripts/m8.11d.sh validate    # V1 (synthetic, end to end, without the prior)
#   scripts/m8.11d.sh dev         # real dev set V4 (volunteer maths `valid`, list v2), with the prior
#   scripts/m8.11d.sh select      # apply the rules, write $WORK/selection.json
#   scripts/m8.11d.sh freeze      # record and lock the chosen checkpoint's hashes
#   scripts/m8.11d.sh test DIR    # once, when asked: list v3, M8.11 A s7 with and without the prior, the pick
#
# WORK (default models/m8.11d) holds models and results, M811 (default
# models/m8.11) the M8.11 models, PRIOR (default
# models/m8.11c/math-v1-train.prior.tsv) the M8.11c LaTeX prior, checked
# against the hash of the rules.
set -euo pipefail
WORK=${WORK:-models/m8.11d}
M811=${M811:-models/m8.11}
PRIOR=${PRIOR:-models/m8.11c/math-v1-train.prior.tsv}
BIN=${BIN:-target/release}
G=data/generated
RULES=eval/thresholds/m8.11d-real.toml
SEEDS=(7 8 9)
TRAINED=(f00 r05 r15 r30)
ARMS=(baseline "${TRAINED[@]}")
VOLUNTEER=$G/inkcommons-volunteer-math
PREVIEW=$M811/a/7
WEIGHT=$(sed -n 's/^prior_weight = //p' $RULES)

check_prior() {
  local want; want=$(sed -n 's/^prior_sha256 = "\(.*\)"/\1/p' $RULES)
  [ "$(sha256sum "$PRIOR" | cut -d' ' -f1)" = "$want" ] || { echo "$PRIOR differs from the rules" >&2; exit 1; }
}

read_set() { # arm seed corpus split name [flags]
  local m=$WORK/$1/$2 out=$WORK/$1/$2/eval/$5
  [ -e "$out/scores.tsv" ] && return 0
  rm -rf "$out"
  mkdir -p "$(dirname "$out")"
  "$BIN/inkrec" math-recognize "$m/pairs" "$m/context" "$3" "$4" "$out" --candidates 5 "${@:6}" > "$out.log"
  "$BIN/inkrec" score-math "$out/references" "$out/hypotheses" > "$out/scores.tsv"
}

case ${1:-} in
inputs)
  [ -e $G/math-v1/valid/index.jsonl ] || { echo "missing $G/math-v1/valid" >&2; exit 1; }
  [ -e "$VOLUNTEER/valid/index.jsonl" ] || { echo "no dev (valid) split in $VOLUNTEER" >&2; exit 1; }
  check_prior
  for a in "${TRAINED[@]}"; do
    for s in "${SEEDS[@]}"; do
      for k in pairs context; do
        [ -e "$WORK/$a/$s/$k/$k.safetensors" ] || { echo "missing $WORK/$a/$s/$k: fetch it first" >&2; exit 1; }
      done
    done
  done
  ;;
baseline)
  for s in "${SEEDS[@]}"; do
    mkdir -p "$WORK/baseline/$s"
    for k in pairs context; do
      [ -e "$M811/a/$s/$k/$k.safetensors" ] || { echo "missing $M811/a/$s/$k" >&2; exit 1; }
      [ -e "$WORK/baseline/$s/$k" ] || ln -s "$(realpath "$M811/a/$s/$k")" "$WORK/baseline/$s/$k"
    done
  done
  ;;
validate)
  for a in "${ARMS[@]}"; do
    for s in "${SEEDS[@]}"; do
      read_set "$a" "$s" $G/math-v1 valid v1
    done
  done
  ;;
dev)
  # Real dev set: list v2, the `valid` split of the volunteer maths corpus,
  # read with the prior as on the site. Lists 1 and 3 are never read here.
  check_prior
  for a in "${ARMS[@]}"; do
    for s in "${SEEDS[@]}"; do
      read_set "$a" "$s" "$VOLUNTEER" valid v4 --list 2 --prior "$PRIOR" "$WEIGHT"
    done
  done
  ;;
select)
  julia --project=ml ml/scripts/m8_11d_select.jl "$RULES" "$WORK" "$WORK/selection.json"
  ;;
freeze)
  # Record the hashes of the chosen checkpoint and of the selection, and
  # make them read-only: `test` refuses to run if they change.
  arm=$(jq -r '"\(.winner)/\(.seed)"' "$WORK/selection.json")
  (cd "$WORK" && sha256sum "$arm/pairs/pairs.safetensors" "$arm/context/context.safetensors" selection.json > frozen.sha256)
  chmod -R a-w "$WORK/$arm" "$WORK/selection.json" "$WORK/frozen.sha256"
  cat "$WORK/frozen.sha256"
  ;;
test)
  # List v3 is read once, only when the maintainer has captured it and asks
  # for it. A second run refuses. List v1 is never read.
  # Usage: scripts/m8.11d.sh test CAPTURE_DIR, a folder under captures/
  # holding one capture ZIP. Exclusions come from the private routing
  # registry (REGISTRY, docs/data/registry.md) are marked unconfirmed in an
  # extracted copy, so the converter drops them (ml/scripts/m8_11d_exclude.jl). The corpus, readings and
  # per-file scores stay in TEST_DIR (private); WORK/test.json gets the
  # aggregates, the date, the capture hash and the model hashes, and marks
  # list v3 as spent. Three readers, all on the same formulas:
  #   m8.11-a7   the M8.11 preview (arm A, seed 7), without the prior
  #   m8.11c     the same models with the prior
  #   m8.11d     the frozen M8.11d pick, with the prior
  # Each is scored as is and with the decimal separators merged (COMMA and
  # `.` count as one class on both sides).
  REGISTRY=${REGISTRY:-$HOME/inkcommons-private/registry.toml}
  TEST_DIR=${TEST_DIR:-$HOME/inkcommons-private/runs/m8.11d/test}
  dir=${2:?usage: scripts/m8.11d.sh test CAPTURE_DIR}
  [ -e "$WORK/test.json" ] || [ -e "$TEST_DIR" ] && { echo "list v3 was already read" >&2; exit 1; }
  [ -e "$WORK/selection.json" ] && [ -e "$WORK/frozen.sha256" ] || { echo "select and freeze first" >&2; exit 1; }
  (cd "$WORK" && sha256sum --quiet -c frozen.sha256) || { echo "frozen checkpoint changed" >&2; exit 1; }
  check_prior
  mapfile -t zips < <(find "$dir" -maxdepth 1 -name '*.zip')
  [ ${#zips[@]} = 1 ] || { echo "expected one capture ZIP in $dir" >&2; exit 1; }
  capture=$(basename "$(realpath "$dir")")
  arm=$(jq -r '"\(.winner)/\(.seed)"' "$WORK/selection.json")
  mkdir -p "$TEST_DIR/input/capture"
  list=$(julia --project=ml ml/scripts/m8_11d_exclude.jl "${zips[0]}" "$REGISTRY" "$capture")
  ids=$(printf '%s' "$list" | jq -R . | jq -s 'map(select(. != ""))')
  unzip -q "${zips[0]}" -d "$TEST_DIR/input/capture"
  m=$TEST_DIR/input/capture/manifest.json
  [ "$(jq --argjson x "$ids" '[.samples[].id] as $all | $x - $all | length' "$m")" = 0 ] ||
    { echo "an excluded sample id is not in the capture" >&2; exit 1; }
  jq --argjson x "$ids" '.samples |= map(if (.id | IN($x[])) then .confirmed = false else . end)' "$m" > "$m.tmp"
  mv "$m.tmp" "$m"
  routed=$(jq -nc --arg z "$(sha256sum "${zips[0]}" | cut -d' ' -f1)" --argjson x "$(jq length <<< "$ids")" '{zip_sha256: $z, excluded: $x}')
  cargo run --quiet --locked --release -p inkcommons-corpora -- convert --format math-capture \
    --dataset inkcommons-volunteer-math --input "$TEST_DIR/input" --out "$TEST_DIR/corpus" > /dev/null
  formulas=$(grep -c '"prompt": *"t[0-9]' "$TEST_DIR/corpus/test/index.jsonl" || true)
  (( formulas > 0 )) || { echo "no list v3 formula in the capture" >&2; exit 1; }
  for name in m8.11-a7 m8.11c m8.11d; do
    case $name in
      m8.11-a7) m=$PREVIEW prior=() ;;
      m8.11c) m=$PREVIEW prior=(--prior "$PRIOR" "$WEIGHT") ;;
      m8.11d) m=$WORK/$arm prior=(--prior "$PRIOR" "$WEIGHT") ;;
    esac
    out=$TEST_DIR/$name
    nice -n 10 "$BIN/inkrec" math-recognize "$m/pairs" "$m/context" "$TEST_DIR/corpus" test "$out" \
      --candidates 5 --list 3 "${prior[@]}" > "$out.log"
    "$BIN/inkrec" score-math "$out/references" "$out/hypotheses" > "$out/scores.tsv"
    for side in references hypotheses; do
      mkdir -p "$out/decimal/$side"
      for f in "$out/$side"/*; do
        sed 's/^\(O, *[^,]*, *\)COMMA,/\1.,/' "$f" > "$out/decimal/$side/$(basename "$f")"
      done
    done
    "$BIN/inkrec" score-math "$out/decimal/references" "$out/decimal/hypotheses" > "$out/decimal/scores.tsv"
  done
  {
    printf '{"list": 3, "read_at": "%s", "capture": "%s", "registry": %s,\n' \
      "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$capture" "$routed"
    printf ' "prior_sha256": "%s", "prior_weight": %s, "formulas": %s, "readers": {\n' \
      "$(sha256sum "$PRIOR" | cut -d' ' -f1)" "$WEIGHT" "$formulas"
    sep=
    for name in m8.11-a7 m8.11c m8.11d; do
      case $name in m8.11d) m=$WORK/$arm ;; *) m=$PREVIEW ;; esac
      score() { awk -F'\t' -v k="$2" '$1 == k { print $2 }' "$1"; }
      printf '%s  "%s": {"models": "%s", "pairs_sha256": "%s", "context_sha256": "%s",\n' "$sep" "$name" \
        "${m#"$WORK"/}" "$(sha256sum "$m/pairs/pairs.safetensors" | cut -d' ' -f1)" \
        "$(sha256sum "$m/context/context.safetensors" | cut -d' ' -f1)"
      for v in as_read: decimal_merged:decimal/; do
        s=$TEST_DIR/$name/${v#*:}scores.tsv
        printf '    "%s": {"exact": %s, "within_2": %s, "symbol_recall": %s, "relation_recall": %s}' \
          "${v%%:*}" "$(score "$s" expression_rate)" "$(score "$s" within_2_errors)" \
          "$(score "$s" symbol_classes_recall)" "$(score "$s" relation_classes_recall)"
        [ "${v%%:*}" = as_read ] && printf ',\n'
      done
      printf '}'
      sep=$',\n'
    done
    printf '\n}}\n'
  } > "$WORK/test.json.tmp"
  jq . "$WORK/test.json.tmp" > "$WORK/test.json" && rm "$WORK/test.json.tmp"
  chmod a-w "$WORK/test.json"
  jq -c '.readers | to_entries[] | [.key, .value.as_read, .value.decimal_merged]' "$WORK/test.json"
  ;;
*)
  sed -n '2,18p' "$0"
  exit 1
  ;;
esac
