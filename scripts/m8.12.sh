#!/usr/bin/env bash
# M8.12: read and select the arms of eval/thresholds/m8.12.toml. Run from
# the repository root, after the models are fetched (scripts/m812/).
#
#   scripts/m8.12.sh inputs              # check models, priors and corpora against the rules
#   scripts/m8.12.sh prior               # build P3 (lists 1 to 5 left out); its SHA-256 goes to selection.json
#   scripts/m8.12.sh link                # link the 18 trained models and the base into $WORK
#   scripts/m8.12.sh dev-list 4 CAPTURE_DIR  # dev prompts of list 4 only, as a private corpus
#   scripts/m8.12.sh dev-list 5 CAPTURE_DIR  # dev prompts of list 5 only, as a private corpus
#   scripts/m8.12.sh groups              # $WORK/r-groups.tsv: sample, group, vocabulary (ids only)
#   scripts/m8.12.sh validate            # V1, V1n, V2 and V2o for every arm and seed (no prior)
#   scripts/m8.12.sh dev                 # R: lists 2, 4 (dev half) and 5 (dev) with the arm's prior
#   scripts/m8.12.sh order-groups        # $WORK/r-order.tsv: the frozen out-of-order test on R (ids only)
#   scripts/m8.12.sh syntax              # decoding arm: R again with --syntax 0, winner and release seed
#   scripts/m8.12.sh order-fix           # decoding arm: R with order-fix v3, on top of the kept syntax setting
#   scripts/m8.12.sh select              # $WORK/selection.json (aggregates only)
#   M812_TEST=amendment-3 scripts/m8.12.sh test-list 4|5 CAPTURE_DIR  # amendment 3: test half only
#   M812_TEST=amendment-3 scripts/m8.12.sh test   # amendment 3: base and c1 on T, once; $WORK/test.json
#
# `select` may run after any step; `syntax` reads its winner and seed.
# The test splits (list 4 u21 to u60, list 5 test) are never extracted by
# the selection steps: `dev-list` copies only the ink and manifest rows of
# dev prompts (the prompt file's `split = "dev"`) and refuses a corpus with
# a test split. The final test is a separate, single reading on the
# maintainer's signal: amendment 3 (`test-list`, `test`, M812_TEST set).
#
# BIN holds inkrec and inkcorpus, built at the rule's commit. Readings are
# single-threaded; JOBS (default 1) run at once, at nice 19. On a shared
# workstation keep JOBS=1 and wait for free memory first.
# Paths (all private or local, never committed):
#   WORK       results and model links  (default $HOME/inkcommons-private/runs/m8.12/select)
#   M812       the 24 trained models    (default models/m8.12)
#   M811D      the base models          (default models/m8.11d/r05)
#   P3         the M8.12 prior          (default models/m8.12-prior.tsv)
#   PC         the M8.11c prior         (default models/m8.11c/math-v1-train.prior.tsv)
#   V1, V1N, V2, V2O  synthetic corpora (default data/generated/math-v1, math-v1-e812, math-m812,
#                                        math-m812-order)
#   ORDER_TSV  sample<TAB>in|out for R by the frozen out-of-order test of
#              rule [data.order] (default $WORK/r-order.tsv; absent: no count)
#   VOLUNTEER  the list 2 dev corpus    (default data/generated/inkcommons-volunteer-math)
set -euo pipefail
RULES=eval/thresholds/m8.12.toml
WORK=${WORK:-$HOME/inkcommons-private/runs/m8.12/select}
M812=${M812:-models/m8.12}
M811D=${M811D:-models/m8.11d/r05}
P3=${P3:-models/m8.12-prior.tsv}
PC=${PC:-models/m8.11c/math-v1-train.prior.tsv}
V1=${V1:-data/generated/math-v1}
V1N=${V1N:-data/generated/math-v1-e812}
V2=${V2:-data/generated/math-m812}
V2O=${V2O:-data/generated/math-m812-order}
ORDER_TSV=${ORDER_TSV:-$WORK/r-order.tsv}
VOLUNTEER=${VOLUNTEER:-data/generated/inkcommons-volunteer-math}
BIN=${BIN:-target/release}
JOBS=${JOBS:-1}
SEEDS=(7 8 9)
TRAINED=(c1 v_new v_mix v_order)
ARMS=(base "${TRAINED[@]}")
PC_SHA=8ef33c4a25c53f2e814130323d3a52198dbd597af9a6c2fca18e134bbcac4dd6 # M8.11c prior (m8.11d-real.toml)

rule() { sed -n "s/^$1 = //p" $RULES | sed 's/ *#.*//' | tr -d '"'; }
sha() { sha256sum "$1" | cut -d' ' -f1; }
check() { [ "$(sha "$1")" = "$2" ] || { echo "$1 differs from the rules" >&2; exit 1; }; }
# v2 arms read with P3, c1 and the base with the M8.11c prior (rule [prior]).
prior_of() { case $1 in v_new|v_mix|v_order) echo "$P3" ;; *) echo "$PC" ;; esac; }
sel() { jq -r "$1" "$WORK/selection.json"; }
models() { echo "$WORK/models/$1/$2/pairs" "$WORK/models/$1/$2/context"; }
wait_jobs() { while [ "$(jobs -rp | wc -l)" -ge "$JOBS" ]; do wait -n; done; }
dev_corpus() { echo "$WORK/list$1-dev/corpus"; }

# read_one NAME PAIRS CONTEXT CORPUS SPLIT [flags]: one reading into $WORK/eval/NAME
read_one() {
  local out=$WORK/eval/$1
  [ -e "$out/per-file.tsv" ] && return 0
  rm -rf "$out"; mkdir -p "$(dirname "$out")"
  nice -n 19 "$BIN/inkrec" math-recognize "$2" "$3" "$4" "$5" "$out" --candidates 5 "${@:6}" > "$out.log"
  "$BIN/inkrec" score-math "$out/references" "$out/hypotheses" > "$out/scores.tsv"
  # Through a file: under pipefail, `sed q` closing the pipe early made
  # score-math panic on a broken pipe and stopped the step.
  "$BIN/inkrec" score-math "$out/references" "$out/hypotheses" --per-file > "$out/per-file.all"
  sed '/^$/q' "$out/per-file.all" | sed '/^$/d' > "$out/per-file.tsv"; rm "$out/per-file.all"
}
# merge_r NAME [OUT]: R = NAME/l2 + NAME/l4 + NAME/l5 (when read) into OUT
# (default NAME/../r), file names and latex.tsv ids prefixed by the list so
# that they stay unique.
merge_r() {
  local base=$WORK/eval/$1 r=${2:-$WORK/eval/$1/../r}
  r=$(realpath -m "$r")
  [ -e "$r/per-file.tsv" ] && return 0
  rm -rf "$r"; mkdir -p "$r/references" "$r/hypotheses"
  echo -e "id\treference\thypothesis" > "$r/latex.tsv"
  for l in l2 l4 l5; do
    [ -e "$base/$l/latex.tsv" ] || continue
    for side in references hypotheses; do
      for f in "$base/$l/$side"/*; do [ -e "$f" ] && cp "$f" "$r/$side/$l-$(basename "$f")"; done
    done
    tail -n +2 "$base/$l/latex.tsv" | sed "s/^/$l-/" >> "$r/latex.tsv"
  done
  "$BIN/inkrec" score-math "$r/references" "$r/hypotheses" > "$r/scores.tsv"
  # Through a file: under pipefail, `sed q` closing the pipe early made
  # score-math panic on a broken pipe and stopped the step.
  "$BIN/inkrec" score-math "$r/references" "$r/hypotheses" --per-file > "$r/per-file.all"
  sed '/^$/q' "$r/per-file.all" | sed '/^$/d' > "$r/per-file.tsv"; rm "$r/per-file.all"
}

case ${1:-} in
inputs)
  check "$PC" "$PC_SHA"
  [ -s "$P3" ] || { echo "missing $P3: run \`scripts/m8.12.sh prior\`" >&2; exit 1; }
  for a in "${TRAINED[@]}"; do for s in "${SEEDS[@]}"; do for k in pairs context; do
    d=$M812/$a/$s/$k
    check "$d/$k.safetensors" "$(jq -r .model_sha256 "$d/run.json")"
  done; done; done
  for s in "${SEEDS[@]}"; do for k in pairs context; do
    [ -e "$M811D/$s/$k/$k.safetensors" ] || { echo "missing $M811D/$s/$k" >&2; exit 1; }
  done; done
  for c in "$V1/valid" "$V1N/valid" "$V2/valid" "$V2O/valid" "$VOLUNTEER/valid"; do
    [ -e "$c/index.jsonl" ] || { echo "missing $c" >&2; exit 1; }
  done
  echo "inputs match the rules; P3 $(sha "$P3")"
  ;;
prior)
  [ -e "$P3" ] && { echo "$P3 exists: $(sha "$P3")"; exit 0; }
  nice -n 19 "$BIN/inkrec" math-prior "$V2,$V1" train "$P3" --exclude-held-out-and-diagnostic
  echo "P3 $(sha "$P3")"
  ;;
link)
  for a in "${TRAINED[@]}"; do for s in "${SEEDS[@]}"; do
    mkdir -p "$WORK/models/$a/$s"
    for k in pairs context; do ln -sfn "$(realpath "$M812/$a/$s/$k")" "$WORK/models/$a/$s/$k"; done
  done; done
  for s in "${SEEDS[@]}"; do
    mkdir -p "$WORK/models/base/$s"
    for k in pairs context; do ln -sfn "$(realpath "$M811D/$s/$k")" "$WORK/models/base/$s/$k"; done
  done
  ;;
dev-list|test-list)
  # Copy the manifest rows, refs and ink of one half only (dev prompts, or
  # with test-list the test prompts), then convert; the converter puts dev
  # prompts in `valid`, test prompts in `test`. test-list is amendment 3's
  # single test reading: it runs only with M812_TEST=amendment-3 and once.
  half=${1%-list}
  n=${2:?usage: scripts/m8.12.sh dev-list|test-list 4|5 CAPTURE_DIR}
  dir=${3:?usage: scripts/m8.12.sh dev-list|test-list 4|5 CAPTURE_DIR}
  case $n in 4|5) ;; *) echo "list 4 or 5 only" >&2; exit 1 ;; esac
  if [ "$half" = test ]; then
    [ "${M812_TEST:-}" = amendment-3 ] || { echo "the test half is extracted only for amendment 3's reading (M812_TEST=amendment-3)" >&2; exit 1; }
    split=test other=valid
  else
    split=valid other=test
  fi
  L=$WORK/list$n-$half
  [ -e "$L/corpus/$split/index.jsonl" ] && { echo "list $n $half corpus already built"; exit 0; }
  dev_ids=$(python3 -I -c 'import sys, tomllib
p = tomllib.load(open(sys.argv[1], "rb"))["prompt"]
print("|".join(x["id"] for x in p if x["split"] == sys.argv[2]))' "data/prompts/math-v$n.toml" "$half")
  want=$(tr '|' '\n' <<< "$dev_ids" | wc -l)
  mapfile -t zips < <(find "$dir" -maxdepth 1 -name '*.zip')
  [ ${#zips[@]} = 1 ] || { echo "expected one capture ZIP in $dir" >&2; exit 1; }
  dev="select(.prompt | test(\"^($dev_ids)\$\"))"
  mkdir -p "$WORK"; chmod 700 "$WORK"
  rm -rf "$L"; mkdir -p "$L/input/capture"; chmod 700 "$L"
  got=$(unzip -p "${zips[0]}" manifest.json | jq "[.samples[] | $dev] | length")
  [ "$got" -ge 1 ] && [ "$got" -le "$want" ] || { echo "list $n: $got $half samples, expected 1 to $want" >&2; exit 1; }
  unzip -p "${zips[0]}" manifest.json | jq ".samples |= map($dev)" > "$L/input/capture/manifest.json"
  mapfile -t files < <(jq -r '.samples[].file' "$L/input/capture/manifest.json")
  unzip -q "${zips[0]}" "${files[@]}" -d "$L/input/capture"
  ids=$(jq -r '[.samples[].id] | join("|")' "$L/input/capture/manifest.json")
  unzip -p "${zips[0]}" refs.tsv | awk -F'\t' -v re="^($ids)\$" '$1 ~ re' > "$L/input/capture/refs.tsv"
  [ "$(wc -l < "$L/input/capture/refs.tsv")" = "$got" ] || { echo "refs.tsv rows differ from the $half samples" >&2; exit 1; }
  # The converter wants consecutive ids (formula-0001, …) whose file is
  # <id>.inkml; dropping the other half leaves gaps, so renumber in
  # capture order and keep the map. The corpus is keyed by prompt, not id.
  python3 -I - "$L/input/capture" <<'EOF'
import json, os, sys
d = sys.argv[1]
m = json.load(open(f"{d}/manifest.json"))
refs = {r.split("\t", 1)[0]: r for r in open(f"{d}/refs.tsv").read().splitlines()}
rows, out = [], []
for i, s in enumerate(m["samples"], 1):
    new = f"formula-{i:04}"
    old, f = s["id"], s["file"]
    assert f == f"{old}.inkml", f
    os.rename(f"{d}/{f}", f"{d}/{new}.inkml.tmp")
    rows.append(f"{old}\t{new}")
    out.append(new + refs[old][len(old):])
    s["id"], s["file"] = new, f"{new}.inkml"
for s in m["samples"]:
    os.rename(f"{d}/{s['file']}.tmp", f"{d}/{s['file']}")
json.dump(m, open(f"{d}/manifest.json", "w"), ensure_ascii=False, indent=2)
open(f"{d}/refs.tsv", "w").write("".join(r + "\n" for r in out))
open(f"{os.path.dirname(os.path.dirname(d))}/id-map.tsv", "w").write("".join(r + "\n" for r in rows))
EOF
  "$BIN/inkcorpus" convert --format math-capture \
    --dataset inkcommons-volunteer-math --input "$L/input" --out "$L/corpus" > /dev/null
  [ ! -e "$L/corpus/$other" ] || { rm -rf "$L"; echo "a formula of the other half reached the corpus: removed" >&2; exit 1; }
  printf '{"list": %s, "zip_sha256": "%s", "%s_samples": %s, "%s_prompts": %s}\n' "$n" \
    "$(sha "${zips[0]}")" "$half" "$(wc -l < "$L/corpus/$split/index.jsonl")" "$half" "$want" > "$L/capture.json"
  cat "$L/capture.json"
  ;;
groups)
  # One row per sample of R (the ids of merge_r): list 2 and 4 are v1
  # groups of their own; list 5 samples carry their prompt's category and
  # vocabulary tags. Ids only, written under the private WORK.
  out=$WORK/r-groups.tsv
  python3 -I - "$VOLUNTEER/valid/index.jsonl" "$(dev_corpus 4)/valid/index.jsonl" \
    "$(dev_corpus 5)/valid/index.jsonl" data/prompts/math-v5.toml "$ORDER_TSV" > "$out" <<'EOF'
import json, os, sys, tomllib
l2, l4, l5, v5, order_tsv = sys.argv[1:]
tags = {p["id"]: p for p in tomllib.load(open(v5, "rb"))["prompt"]}
# Amendment 1: the writing order of each sample, when the frozen test ran.
order = {}
if os.path.exists(order_tsv):
    for line in open(order_tsv):
        k, v = line.rstrip("\n").split("\t")[:2]
        assert v in ("in", "out"), line
        order[k] = v
print("sample\tgroup\tvocabulary" + ("\torder" if order else ""))
def emit(sample, group, vocabulary):
    row = f"{sample}\t{group}\t{vocabulary}"
    if order:
        row += "\t" + order[sample]
    print(row)
def rows(path, prefix, want):
    if not os.path.exists(path):
        return
    for line in open(path):
        r = json.loads(line)
        prompt = r.get("prompt", "")
        if not prompt.startswith(want):
            continue
        sample = f"{prefix}-{r['id']:08}-0"
        if prefix == "l5":
            t = tags[prompt]
            assert t["split"] == "dev", prompt
            emit(sample, t["category"], t["vocabulary"])
        else:
            emit(sample, f"list{prefix[1]}", "v1")
rows(l2, "l2", "d")
rows(l4, "l4", "u")
rows(l5, "l5", "g")
EOF
  cut -f2,3 "$out" | tail -n +2 | sort | uniq -c
  ;;
validate)
  for a in "${ARMS[@]}"; do for s in "${SEEDS[@]}"; do
    # shellcheck disable=SC2046
    { wait_jobs; read_one "$a/$s/v1" $(models "$a" "$s") "$V1" valid & }
    # shellcheck disable=SC2046
    { wait_jobs; read_one "$a/$s/v1n" $(models "$a" "$s") "$V1N" valid & }
    # shellcheck disable=SC2046
    { wait_jobs; read_one "$a/$s/v2" $(models "$a" "$s") "$V2" valid & }
    # shellcheck disable=SC2046
    { wait_jobs; read_one "$a/$s/v2o" $(models "$a" "$s") "$V2O" valid & }
  done; done
  wait
  ;;
dev)
  [ -e "$(dev_corpus 4)/valid/index.jsonl" ] || { echo "build the list 4 dev corpus first" >&2; exit 1; }
  [ -e "$(dev_corpus 5)/valid/index.jsonl" ] ||
    echo "no list 5 dev corpus: R is lists 2 and 4 only (rule [data]); the report says so" >&2
  w=$(rule weight)
  for a in "${ARMS[@]}"; do for s in "${SEEDS[@]}"; do
    p=$(prior_of "$a")
    # shellcheck disable=SC2046
    { wait_jobs; read_one "$a/$s/parts/l2" $(models "$a" "$s") "$VOLUNTEER" valid --list 2 --prior "$p" "$w" & }
    # shellcheck disable=SC2046
    { wait_jobs; read_one "$a/$s/parts/l4" $(models "$a" "$s") "$(dev_corpus 4)" valid --list 4 --prior "$p" "$w" & }
    if [ -e "$(dev_corpus 5)/valid/index.jsonl" ]; then
      # shellcheck disable=SC2046
      { wait_jobs; read_one "$a/$s/parts/l5" $(models "$a" "$s") "$(dev_corpus 5)" valid --list 5 --prior "$p" "$w" & }
    fi
  done; done
  wait
  for a in "${ARMS[@]}"; do for s in "${SEEDS[@]}"; do merge_r "$a/$s/parts"; done; done
  ;;
syntax)
  a=$(sel .winner) s=$(sel .release_seed)
  [ "$a" = base ] && { echo "the base won: no decoding arm"; exit 0; }
  [ "$s" = null ] && { echo "no release seed yet: run select" >&2; exit 1; }
  p=$(prior_of "$a") w=$(rule weight) pen=$(rule syntax_penalty)
  # shellcheck disable=SC2046
  { wait_jobs; read_one "$a/$s/syntax/l2" $(models "$a" "$s") "$VOLUNTEER" valid --list 2 --prior "$p" "$w" --syntax "$pen" & }
  # shellcheck disable=SC2046
  { wait_jobs; read_one "$a/$s/syntax/l4" $(models "$a" "$s") "$(dev_corpus 4)" valid --list 4 --prior "$p" "$w" --syntax "$pen" & }
  if [ -e "$(dev_corpus 5)/valid/index.jsonl" ]; then
    # shellcheck disable=SC2046
    { wait_jobs; read_one "$a/$s/syntax/l5" $(models "$a" "$s") "$(dev_corpus 5)" valid --list 5 --prior "$p" "$w" --syntax "$pen" & }
  fi
  wait
  merge_r "$a/$s/syntax" "$WORK/eval/$a/$s/r-syntax"
  ;;
order-groups)
  # Rule [data.order]: the frozen test, on the dev corpora of R only.
  check eval/order/r-order.jl "$(rule out_of_order_test_sha256)"
  out=$WORK/r-order.tsv
  [ -e "$out" ] && { echo "$out exists"; exit 0; }
  julia --project="${ML:-ml}" eval/order/r-order.jl l2 "$VOLUNTEER" valid "$out.tmp"
  julia --project="${ML:-ml}" eval/order/r-order.jl l4 "$(dev_corpus 4)" valid "$out.tmp"
  [ -e "$(dev_corpus 5)/valid/index.jsonl" ] &&
    julia --project="${ML:-ml}" eval/order/r-order.jl l5 "$(dev_corpus 5)" valid "$out.tmp"
  mv "$out.tmp" "$out"
  cut -f2 "$out" | sort | uniq -c
  echo "now run \`groups\` again to add the order column"
  ;;
order-fix)
  # Rule [decoding.order]: order-fix v3 on copies of the dev corpora, read
  # with the winner, release seed, prior and the kept syntax setting.
  a=$(sel .winner) s=$(sel .release_seed)
  [ "$a" = base ] && { echo "the base won: no decoding arm"; exit 0; }
  kept=$(sel .syntax_arm.kept)
  [ "$kept" = null ] && { echo "decide the syntax arm first (syntax, select)" >&2; exit 1; }
  check eval/order/order-fix-v3.jl "$(rule script_sha256)"
  p=$(prior_of "$a") w=$(rule weight) extra=()
  [ "$kept" = true ] && extra=(--syntax "$(rule syntax_penalty)")
  F=$WORK/orderfix; mkdir -p "$F"
  for l in 2 4 5; do
    case $l in 2) src=$VOLUNTEER ;; *) src=$(dev_corpus $l) ;; esac
    [ -e "$src/valid/index.jsonl" ] || continue
    if [ ! -e "$F/l$l/applied.tsv" ]; then
      rm -rf "$F/l$l"; mkdir -p "$F/l$l/corpus"
      cp "$src/manifest.json" "$F/l$l/corpus/" 2>/dev/null || true
      cp -r "$src/valid" "$F/l$l/corpus/"
      julia --project="${ML:-ml}" eval/order/order-fix-v3.jl "$F/l$l/corpus" "$(rule mode)" "$F/l$l/applied.tsv.tmp"
      mv "$F/l$l/applied.tsv.tmp" "$F/l$l/applied.tsv"
    fi
    # shellcheck disable=SC2046
    { wait_jobs; read_one "$a/$s/orderfix/l$l" $(models "$a" "$s") "$F/l$l/corpus" valid --list $l --prior "$p" "$w" "${extra[@]}" & }
  done
  wait
  merge_r "$a/$s/orderfix" "$WORK/eval/$a/$s/r-orderfix"
  ;;
test)
  # Amendment 3: the single test reading, base and c1 side by side (3 seeds,
  # the M8.11c prior, default decoding), on the list 4 test half and the
  # list 5 test split; then the aggregates of [amendment3]. Read once: the
  # step stops if any test reading already exists.
  [ "${M812_TEST:-}" = amendment-3 ] || { echo "the test is read only for amendment 3 (M812_TEST=amendment-3)" >&2; exit 1; }
  for l in 4 5; do [ -e "$WORK/list$l-test/corpus/test/index.jsonl" ] || { echo "run test-list $l first" >&2; exit 1; }; done
  [ -e "$WORK/test.json" ] && { echo "the test was read: $WORK/test.json"; exit 0; }
  [ -n "$(find "$WORK/eval" -path '*/test-parts/*' -name per-file.tsv 2>/dev/null)" ] &&
    { echo "test readings exist without test.json: not read again; run test-report" >&2; exit 1; }
  w=$(rule weight)
  for a in base c1; do for s in "${SEEDS[@]}"; do
    p=$(prior_of "$a")
    for l in 4 5; do
      # shellcheck disable=SC2046
      { wait_jobs; read_one "$a/$s/test-parts/l$l" $(models "$a" "$s") "$WORK/list$l-test/corpus" test --list "$l" --prior "$p" "$w" & }
    done
  done; done
  wait
  for a in base c1; do for s in "${SEEDS[@]}"; do merge_r "$a/$s/test-parts" "$WORK/eval/$a/$s/t"; done; done
  "$0" test-report
  ;;
test-report)
  # T groups (ids only): list 4 test is v1 ("list4"); list 5 test samples
  # carry their prompt's category and vocabulary tags.
  python3 -I - "$WORK/list4-test/corpus/test/index.jsonl" "$WORK/list5-test/corpus/test/index.jsonl" \
    data/prompts/math-v5.toml > "$WORK/t-groups.tsv" <<'EOF'
import json, sys, tomllib
l4, l5, v5 = sys.argv[1:]
tags = {p["id"]: p for p in tomllib.load(open(v5, "rb"))["prompt"]}
print("sample\tgroup\tvocabulary")
for path, prefix in ((l4, "l4"), (l5, "l5")):
    for line in open(path):
        r = json.loads(line)
        sample = f"{prefix}-{r['id']:08}-0"
        if prefix == "l5":
            t = tags[r["prompt"]]
            assert t["split"] == "test", r["prompt"]
            print(f"{sample}\t{t['category']}\t{t['vocabulary']}")
        else:
            assert r["prompt"].startswith("u") and int(r["prompt"][1:]) >= 21, r["prompt"]
            print(f"{sample}\tlist4\tv1")
EOF
  cut -f2,3 "$WORK/t-groups.tsv" | tail -n +2 | sort | uniq -c
  julia --project="${ML:-ml}" ml/scripts/m8_12_test.jl "$RULES" "$WORK" "$WORK/test.json"
  ;;
select)
  julia --project="${ML:-ml}" ml/scripts/m8_12_select.jl "$RULES" "$WORK" "$WORK/selection.json"
  # Inputs recorded with the aggregates (rule [base] and [prior]).
  jq --arg p3 "$(sha "$P3")" --arg pc "$(sha "$PC")" \
    '. + {p3_sha256: $p3, mc_prior_sha256: $pc}' "$WORK/selection.json" > "$WORK/selection.json.tmp"
  mv "$WORK/selection.json.tmp" "$WORK/selection.json"
  ;;
*)
  sed -n '2,34p' "$0"; exit 1
  ;;
esac
