#!/usr/bin/env bash
# M8.11f: LaTeX priors from formula text and language-model samples, read on
# the real dev set. Rules: eval/thresholds/m8.11f-latex-prior.toml. Run from
# the repository root after building the release binary inkrec.
#
#   scripts/m811f/fetch.sh SOURCE ...   # sources and candidates (see that file)
#   scripts/m8.11f.sh corpus            # canonical corpora per source and per variant
#   (remote)                            # fine-tuning and sampling: scripts/m811f/README.md
#   scripts/m8.11f.sh samples           # canonicalise the fetched model samples
#   scripts/m8.11f.sh priors            # version 2 priors of the four new arms
#   scripts/m8.11f.sh dev               # every arm and weight on list v2 (scoring only)
#   scripts/m8.11f.sh select            # apply the rules, write $WORK/selection.json
#
# ARMS (default "p-text s-text p-lm s-lm") limits dev to some new arms, for
# example the text arms before the samples come back. WORK (default
# models/m8.11f) holds priors, samples and results. READER
# (default models/m8.11d/r05/9) is the frozen M8.11d pick, TRIGRAM (default
# models/m8.11c/math-v1-train.prior.tsv) the M8.11c prior, VOLUNTEER the
# volunteer maths corpus, MATH_V4 the list 4 copy: each is checked against
# the hashes of the rules.
set -euo pipefail
WORK=${WORK:-models/m8.11f}
READER=${READER:-models/m8.11d/r05/9}
TRIGRAM=${TRIGRAM:-models/m8.11c/math-v1-train.prior.tsv}
VOLUNTEER=${VOLUNTEER:-data/generated/inkcommons-volunteer-math}
MATH_V4=${MATH_V4:-data/prompts/math-v4.toml}
BIN=${BIN:-target/release}
F=data/generated/formulas
RULES=eval/thresholds/m8.11f-latex-prior.toml
rule() { sed -n "s/^$1 = //p" $RULES | tr -d '"'; }
list() { sed -n "s/^$1 = \[\(.*\)\]/\1/p" $RULES | tr -d '",'; }
check() { # file key
  [ "$(sha256sum "$1" | cut -d' ' -f1)" = "$(rule "$2")" ] || { echo "$1 differs from $2 in the rules" >&2; exit 1; }
}
held_out() {
  check "$MATH_V4" math_v4_sha256
  echo data/prompts/math-v1.toml data/prompts/math-v2.toml data/prompts/math-v3.toml \
    data/prompts/math-eval-v1.toml "$MATH_V4"
}
build_prior() { # out inputs...: smallest min count of the rules under max_bytes
  local out=$1; shift
  local order max; order=$(rule order); max=$(rule max_bytes)
  for m in $(list min_counts); do
    "$BIN/inkrec" latex-prior "$out" "$order" "$m" "$@" > "$out.log"
    if [ "$(stat -c %s "$out")" -le "$max" ]; then
      echo "min_count $m" >> "$out.log"; cat "$out.log"; return 0
    fi
  done
  echo "$out: above $max bytes at every min count" >&2; exit 1
}

case ${1:-} in
corpus)
  mkdir -p "$F"
  for s in $(list bysa); do
    [ -s "$F/candidates/$s.txt" ] || { echo "no candidates for $s: run scripts/m811f/fetch.sh" >&2; exit 1; }
    # shellcheck disable=SC2046
    "$BIN/inkrec" formula-corpus "$F/$s.txt" "$F/candidates/$s.txt" --held-out $(held_out)
  done
  for v in permissive bysa; do
    files=(); for s in $(list "$v"); do files+=("$F/$s.txt"); done
    # shellcheck disable=SC2046
    "$BIN/inkrec" formula-corpus "$F/$v.txt" "${files[@]}" --held-out $(held_out)
    # Attribution that travels with every artefact built from this variant.
    R=${RAW:-data/raw/formulas}
    {
      echo "Formula text used to build this artefact (M8.11f, ADR 0022 section 3)."
      echo
      for s in $(list "$v"); do
        case $s in
          grammar) echo "- InkCommons synthetic formula grammar, MIT, https://github.com/InkCommons/inkcommons-recognition" ;;
          math-competition) echo "- MATH dataset (Hendrycks et al. 2021), MIT, https://github.com/hendrycks/math" ;;
          textbooks) echo "- Open textbooks, first editions, CC BY 4.0, Rice University (OpenStax):"
            echo "  College Algebra, Algebra and Trigonometry, Precalculus, Prealgebra, Elementary Algebra,"
            echo "  Intermediate Algebra; https://github.com/openstax/osbooks-college-algebra-bundle/tree/b32463c3eed4f25be9b91e74c014c57ddc865a3d"
            echo "  and https://github.com/openstax/osbooks-prealgebra-bundle/tree/5558c090247066bc2cd28a0db5a1ea9e9f1a2e92" ;;
          arxiv) echo "- arXiv papers under CC BY 4.0 or CC0 1.0, by their authors:"
            cut -f2,3 "$R/arxiv/FETCH.tsv" | sed 's/^/  /' ;;
          wikipedia) echo "- Wikipedia articles, CC BY-SA 4.0, by their contributors (title, revision):"
            jq -r '"  https://en.wikipedia.org/w/index.php?oldid=\(.revid) \(.title)"' "$R/wikipedia/pages.jsonl" ;;
          qa) echo "- Mathematics question-and-answer site, data dump 2024-04-02, CC BY-SA 2.5/3.0/4.0 by post date,"
            echo "  by its contributors: https://archive.org/details/stackexchange_20240402 (math.stackexchange.com)" ;;
        esac
      done
    } > "$F/ATTRIBUTION-$v.txt"
  done
  ;;
samples)
  for v in permissive bysa; do
    [ -s "$WORK/$v/samples.txt" ] || { echo "no samples for $v: collect them first" >&2; exit 1; }
    # shellcheck disable=SC2046
    "$BIN/inkrec" formula-corpus "$WORK/$v/samples.canonical.txt" --repeats "$WORK/$v/samples.txt" --held-out $(held_out)
  done
  ;;
priors)
  mkdir -p "$WORK/priors"
  build_prior "$WORK/priors/p-text.tsv" "$F/permissive.txt"
  build_prior "$WORK/priors/s-text.tsv" "$F/bysa.txt"
  [ "${ARMS:-}" = "p-text s-text" ] && exit 0
  build_prior "$WORK/priors/p-lm.tsv" "$F/permissive.txt" "$WORK/permissive/samples.canonical.txt"
  build_prior "$WORK/priors/s-lm.tsv" "$F/bysa.txt" "$WORK/bysa/samples.canonical.txt"
  (cd "$WORK/priors" && sha256sum ./*.tsv > SHA256SUMS && cat SHA256SUMS)
  ;;
dev)
  check "$TRIGRAM" trigram_sha256
  check "$READER/pairs/pairs.safetensors" pairs_sha256
  check "$READER/context/context.safetensors" context_sha256
  [ -e "$VOLUNTEER/valid/index.jsonl" ] || { echo "no dev (valid) split in $VOLUNTEER" >&2; exit 1; }
  n=$(rule list)
  read_arm() { # name dir [flags]
    local out=$WORK/eval/$1
    [ -e "$out/scores.tsv" ] && return 0
    rm -rf "$out"; mkdir -p "$(dirname "$out")"
    nice -n 10 "$BIN/inkrec" math-recognize "$READER/pairs" "$READER/context" "$VOLUNTEER" valid "$out" \
      --candidates 5 --list "$n" "${@:2}" > "$out.log"
    "$BIN/inkrec" score-math "$out/references" "$out/hypotheses" > "$out/scores.tsv"
  }
  read_arm none
  for w in $(list weights); do
    read_arm "trigram/$w" --prior "$TRIGRAM" "$w"
    for a in ${ARMS:-p-text s-text p-lm s-lm}; do
      read_arm "$a/$w" --prior "$WORK/priors/$a.tsv" "$w"
    done
  done
  ;;
select)
  julia --project=ml ml/scripts/m8_11f_select.jl "$RULES" "$WORK" "$WORK/selection.json"
  ;;
*)
  sed -n 2,19p "$0"; exit 1
  ;;
esac
