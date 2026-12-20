#!/usr/bin/env bash
# M8.11e: validate and select the arms of eval/thresholds/m8.11e.toml
# (with amendment 1, the prior arm). Run from the repository root.
#
#   scripts/m8.11e.sh inputs            # check models, priors and corpora against the rules
#   scripts/m8.11e.sh link              # link the trained arms and the baselines into $WORK
#   scripts/m8.11e.sh list4 CAPTURE_DIR # dev half of list 4 (u01 to u20) only, as a private corpus
#   scripts/m8.11e.sh validate          # V1 and V6 (synthetic, without a prior)
#   scripts/m8.11e.sh dev               # D: list 2 and the list 4 dev half, with the arm's prior at 0.25
#   scripts/m8.11e.sh weights           # steps 3 and 4: the checkpoint on D at every P2 weight
#   scripts/m8.11e.sh prior-arm         # step 4a: P2 against p-text, list 4 dev half
#   scripts/m8.11e.sh decoding          # step 5: single or fusion, structure off or 0.5, list 4 dev half
#   scripts/m8.11e.sh select            # write $WORK/selection.json (aggregates only)
#
# Each step after `dev` reads $WORK/selection.json, written by `select`
# with what is known so far; run `select` again after each step.
#
# The test half of list 4 (u21 to u60) is never extracted here: `list4`
# copies only the ink and manifest rows of dev prompts. The final test is a
# separate, single reading on the maintainer's signal.
#
# BIN holds inkrec and inkcorpus, built at the rule commit (c7cdf96) so that
# no later reader change enters the comparison.
# Readings are single-threaded; JOBS (default 1) run at once, at nice 19.
# Paths (all private or local, never committed):
#   WORK     results and model links    (default $HOME/inkcommons-private/runs/m8.11e/select)
#   M811E    the 9 trained arms         (default models/m8.11e)
#   M811D    the M8.11d models          (default models/m8.11d/r05)
#   M811A    the M8.11 arm A models     (default models/m8.11/a)
#   P2       the M8.11e trigram prior   (default models/m8.11e-prior.tsv)
#   PC       the M8.11c prior           (default models/m8.11c/math-v1-train.prior.tsv)
#   PTEXT    the M8.11f p-text prior    (default $HOME/.cache/m811f/p-text.tsv)
#   V1, V6   synthetic corpora          (default data/generated/math-v1, math-m811e)
#   VOLUNTEER the list 2 dev corpus     (default data/generated/inkcommons-volunteer-math)
set -euo pipefail
RULES=eval/thresholds/m8.11e.toml
WORK=${WORK:-$HOME/inkcommons-private/runs/m8.11e/select}
M811E=${M811E:-models/m8.11e}
M811D=${M811D:-models/m8.11d/r05}
M811A=${M811A:-models/m8.11/a}
P2=${P2:-models/m8.11e-prior.tsv}
PC=${PC:-models/m8.11c/math-v1-train.prior.tsv}
PTEXT=${PTEXT:-$HOME/.cache/m811f/p-text.tsv}
V1=${V1:-data/generated/math-v1}
V6=${V6:-data/generated/math-m811e}
VOLUNTEER=${VOLUNTEER:-data/generated/inkcommons-volunteer-math}
L4=$WORK/list4-dev
BIN=${BIN:-target/release}
JOBS=${JOBS:-1}
SEEDS=(7 8 9)
TRAINED=(n00 n05 n15)
PC_SHA=8ef33c4a25c53f2e814130323d3a52198dbd597af9a6c2fca18e134bbcac4dd6 # M8.11c prior (m8.11d-real.toml)

rule() { sed -n "s/^$1 = //p" $RULES | sed 's/ *#.*//' | tr -d '"'; }
sha() { sha256sum "$1" | cut -d' ' -f1; }
check() { [ "$(sha "$1")" = "$2" ] || { echo "$1 differs from the rules" >&2; exit 1; }; }
prior_of() { case $1 in m8.11c|m8.11d) echo "$PC" ;; *) echo "$P2" ;; esac; }
seeds_of() { case $1 in m8.11c) echo 7 ;; *) echo "${SEEDS[@]}" ;; esac; }
sel() { jq -r "$1" "$WORK/selection.json"; }

# read NAME PAIRS CONTEXT CORPUS SPLIT [flags]: one reading into $WORK/eval/NAME
read_one() {
  local out=$WORK/eval/$1
  [ -e "$out/scores.tsv" ] && return 0
  rm -rf "$out"; mkdir -p "$(dirname "$out")"
  nice -n 19 "$BIN/inkrec" math-recognize "$2" "$3" "$4" "$5" "$out" --candidates 5 "${@:6}" > "$out.log"
  "$BIN/inkrec" score-math "$out/references" "$out/hypotheses" > "$out/scores.tsv"
}
# D: list 2 and the list 4 dev half scored together, 60 formulas.
merge_d() { # NAME (reads NAME/l2 and NAME/l4 exist)
  local d=$WORK/eval/$1/d
  [ -e "$d/scores.tsv" ] && return 0
  rm -rf "$d"
  for side in references hypotheses; do
    mkdir -p "$d/$side"
    for l in l2 l4; do
      for f in "$WORK/eval/$1/$l/$side"/*; do cp "$f" "$d/$side/$l-$(basename "$f")"; done
    done
  done
  { head -1 "$WORK/eval/$1/l2/latex.tsv"; tail -n +2 -q "$WORK/eval/$1/l2/latex.tsv" "$WORK/eval/$1/l4/latex.tsv"; } > "$d/latex.tsv"
  "$BIN/inkrec" score-math "$d/references" "$d/hypotheses" > "$d/scores.tsv"
}
models() { echo "$WORK/models/$1/$2/pairs" "$WORK/models/$1/$2/context"; }
wait_jobs() { while [ "$(jobs -rp | wc -l)" -ge "$JOBS" ]; do wait -n; done; }

case ${1:-} in
inputs)
  check "$P2" "$(rule p2_sha256)"
  check "$PTEXT" "$(rule candidate_sha256)"
  check "$PC" "$PC_SHA"
  for a in "${TRAINED[@]}"; do for s in "${SEEDS[@]}"; do for k in pairs context; do
    want=$(jq -r .model_sha256 "$M811E/$a/$s/$k/run.json")
    check "$M811E/$a/$s/$k/$k.safetensors" "$want"
    [ "$(jq -r .engine_commit "$M811E/$a/$s/$k/run.json")" = "$(rule cursive_commit)" ] ||
      { echo "$a/$s/$k: engine commit differs from the rules" >&2; exit 1; }
  done; done; done
  for s in "${SEEDS[@]}"; do for k in pairs context; do
    [ -e "$M811D/$s/$k/$k.safetensors" ] || { echo "missing $M811D/$s/$k" >&2; exit 1; }
  done; done
  for c in "$V1/valid" "$V6/valid" "$VOLUNTEER/valid"; do
    [ -e "$c/index.jsonl" ] || { echo "missing $c" >&2; exit 1; }
  done
  echo "inputs match the rules"
  ;;
link)
  for a in "${TRAINED[@]}"; do for s in "${SEEDS[@]}"; do
    mkdir -p "$WORK/models/$a/$s"
    for k in pairs context; do ln -sfn "$(realpath "$M811E/$a/$s/$k")" "$WORK/models/$a/$s/$k"; done
  done; done
  for s in "${SEEDS[@]}"; do
    mkdir -p "$WORK/models/m8.11d/$s"
    for k in pairs context; do ln -sfn "$(realpath "$M811D/$s/$k")" "$WORK/models/m8.11d/$s/$k"; done
  done
  mkdir -p "$WORK/models/m8.11c/7"
  for k in pairs context; do ln -sfn "$(realpath "$M811A/7/$k")" "$WORK/models/m8.11c/7/$k"; done
  ;;
list4)
  # Copy the manifest rows and ink of the dev prompts (u01 to u20) only,
  # then convert; the converter puts list 4 dev prompts in `valid`.
  dir=${2:?usage: scripts/m8.11e.sh list4 CAPTURE_DIR}
  [ -e "$L4/corpus/valid/index.jsonl" ] && { echo "list 4 dev corpus already built"; exit 0; }
  mapfile -t zips < <(find "$dir" -maxdepth 1 -name '*.zip')
  [ ${#zips[@]} = 1 ] || { echo "expected one capture ZIP in $dir" >&2; exit 1; }
  dev='select(.prompt | test("^u(0[1-9]|1[0-9]|20)$"))'
  rm -rf "$L4"; mkdir -p "$L4/input/capture"; chmod 700 "$WORK" "$L4"
  unzip -p "${zips[0]}" manifest.json | jq "[.samples[] | $dev] | length" | grep -qx 20 ||
    { echo "expected 20 dev samples" >&2; exit 1; }
  unzip -p "${zips[0]}" manifest.json | jq ".samples |= map($dev)" > "$L4/input/capture/manifest.json"
  mapfile -t files < <(jq -r '.samples[].file' "$L4/input/capture/manifest.json")
  unzip -q "${zips[0]}" "${files[@]}" -d "$L4/input/capture"
  # refs.tsv: one row per sample, keyed by sample id; keep the dev rows only.
  ids=$(jq -r '[.samples[].id] | join("|")' "$L4/input/capture/manifest.json")
  unzip -p "${zips[0]}" refs.tsv | awk -F'\t' -v re="^($ids)\$" '$1 ~ re' > "$L4/input/capture/refs.tsv"
  [ "$(wc -l < "$L4/input/capture/refs.tsv")" = 20 ] || { echo "expected 20 dev rows in refs.tsv" >&2; exit 1; }
  "$BIN/inkcorpus" convert --format math-capture \
    --dataset inkcommons-volunteer-math --input "$L4/input" --out "$L4/corpus" > /dev/null
  [ ! -e "$L4/corpus/test" ] || { echo "a test formula reached the corpus" >&2; exit 1; }
  printf '{"zip_sha256": "%s", "dev_samples": %s}\n' "$(sha "${zips[0]}")" \
    "$(wc -l < "$L4/corpus/valid/index.jsonl")" > "$L4/capture.json"
  cat "$L4/capture.json"
  ;;
validate)
  for a in m8.11d "${TRAINED[@]}"; do for s in "${SEEDS[@]}"; do
    # shellcheck disable=SC2046
    { wait_jobs; read_one "$a/$s/v1" $(models "$a" "$s") "$V1" valid & }
    # shellcheck disable=SC2046
    { wait_jobs; read_one "$a/$s/v6" $(models "$a" "$s") "$V6" valid & }
  done; done
  wait
  ;;
dev)
  [ -e "$L4/corpus/valid/index.jsonl" ] || { echo "build the list 4 dev corpus first" >&2; exit 1; }
  w=$(rule selection_weight)
  for a in m8.11c m8.11d "${TRAINED[@]}"; do for s in $(seeds_of "$a"); do
    p=$(prior_of "$a")
    # shellcheck disable=SC2046
    { wait_jobs; read_one "$a/$s/w$w/l2" $(models "$a" "$s") "$VOLUNTEER" valid --list 2 --prior "$p" "$w" & }
    # shellcheck disable=SC2046
    { wait_jobs; read_one "$a/$s/w$w/l4" $(models "$a" "$s") "$L4/corpus" valid --list 4 --prior "$p" "$w" & }
  done; done
  wait
  for a in m8.11c m8.11d "${TRAINED[@]}"; do for s in $(seeds_of "$a"); do merge_d "$a/$s/w$w"; done; done
  ;;
weights)
  a=$(sel .winner) s=$(sel .seed)
  [ "$a" = m8.11d ] && { echo "the baseline won: its published prior stays"; exit 0; }
  for w in $(rule weights | tr -d '[],'); do
    # shellcheck disable=SC2046
    { wait_jobs; read_one "$a/$s/w$w/l2" $(models "$a" "$s") "$VOLUNTEER" valid --list 2 --prior "$P2" "$w" & }
    # shellcheck disable=SC2046
    { wait_jobs; read_one "$a/$s/w$w/l4" $(models "$a" "$s") "$L4/corpus" valid --list 4 --prior "$P2" "$w" & }
  done
  wait
  for w in $(rule weights | tr -d '[],'); do merge_d "$a/$s/w$w"; done
  ;;
prior-arm)
  a=$(sel .winner) s=$(sel .seed) w=$(sel .prior_weight)
  # shellcheck disable=SC2046
  read_one "$a/$s/ptext$w/l4" $(models "$a" "$s") "$L4/corpus" valid --list 4 --prior "$PTEXT" "$w"
  ;;
decoding)
  a=$(sel .winner) s=$(sel .seed) w=$(sel .prior_weight) pname=$(sel .prior)
  case $pname in P2|M8.11c) p=$(prior_of "$a") ;; p-text) p=$PTEXT ;; *) echo "unknown prior $pname" >&2; exit 1 ;; esac
  # The fused reader lists the checkpoint first, then the other seeds.
  pairs=$WORK/models/$a/$s/pairs context=$WORK/models/$a/$s/context
  for o in "${SEEDS[@]}"; do [ "$o" = "$s" ] && continue
    pairs+=,$WORK/models/$a/$o/pairs context+=,$WORK/models/$a/$o/context; done
  tag=$pname-$w
  { wait_jobs; read_one "decoding/$tag/single-s0.5" $(models "$a" "$s") "$L4/corpus" valid --list 4 --prior "$p" "$w" --structure 0.5 & }
  { wait_jobs; read_one "decoding/$tag/fusion-off" "$pairs" "$context" "$L4/corpus" valid --list 4 --prior "$p" "$w" --fuse-nbest & }
  { wait_jobs; read_one "decoding/$tag/fusion-s0.5" "$pairs" "$context" "$L4/corpus" valid --list 4 --prior "$p" "$w" --fuse-nbest --structure 0.5 & }
  wait
  ;;
select)
  julia --project="${ML:-ml}" ml/scripts/m8_11e_select.jl "$RULES" "$WORK" "$WORK/selection.json"
  ;;
*)
  sed -n '2,32p' "$0"; exit 1
  ;;
esac
