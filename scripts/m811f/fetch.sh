#!/usr/bin/env bash
# M8.11f: fetch the formula text sources accepted in ADR 0022 (section 3)
# and turn them into formula candidates. Run from the repository root.
#
#   scripts/m811f/fetch.sh math        # MATH competition problems (MIT)
#   scripts/m811f/fetch.sh wikipedia   # <math> of school-maths articles (CC BY-SA 4.0)
#   scripts/m811f/fetch.sh textbooks   # first-edition open textbooks, CC BY 4.0 commits
#   scripts/m811f/fetch.sh arxiv       # arXiv papers whose own licence is CC BY or CC0
#   scripts/m811f/fetch.sh qa          # 2024-04-02 Q&A site dump (CC BY-SA), archived copy
#   scripts/m811f/fetch.sh grammar     # our synthetic formula lines (MIT), from GRAMMAR_INDEX
#   scripts/m811f/fetch.sh candidates  # formula-extract on every fetched source
#
# Raw files go to RAW (default data/raw/formulas, ignored by git), candidates
# to OUT (default data/generated/formulas). Every download is logged with its
# URL, date and SHA-256 in $RAW/<source>/FETCH.tsv. Non-commercial sources are
# never fetched: no MathPile, no Project Euler, no textbook second editions
# or calculus volumes.
set -euo pipefail
RAW=${RAW:-data/raw/formulas}
OUT=${OUT:-data/generated/formulas}
BIN=${BIN:-target/release}
UA="InkCommons-formula-fetch/0.1 (+https://github.com/InkCommons/inkcommons-recognition)"
GRAMMAR_INDEX=${GRAMMAR_INDEX:-data/generated/math-v1/train/index.jsonl}

log() { # source url file
  printf '%s\t%s\t%s\t%s\n' "$(date -u +%FT%TZ)" "$2" "$3" "$(sha256sum "$3" | cut -d' ' -f1)" >> "$RAW/$1/FETCH.tsv"
}
get() { curl -sSfL --retry 10 --retry-delay 30 -A "$UA" "$@"; }

math() {
  local dir=$RAW/math-competition; mkdir -p "$dir"
  local api=https://datasets-server.huggingface.co/rows
  local revision; revision=$(get https://huggingface.co/api/datasets/EleutherAI/hendrycks_math | jq -r .sha)
  printf 'revision\t%s\n' "$revision" > "$dir/REVISION"
  : > "$dir/rows.jsonl"
  for config in algebra counting_and_probability geometry intermediate_algebra number_theory prealgebra precalculus; do
    for split in train test; do
      local offset=0
      while :; do
        local page; page=$(get "$api?dataset=EleutherAI/hendrycks_math&config=$config&split=$split&offset=$offset&length=100")
        local n; n=$(jq '.rows | length' <<<"$page")
        [ "$n" -gt 0 ] || break
        jq -c '.rows[].row | {problem, solution}' <<<"$page" >> "$dir/rows.jsonl"
        offset=$((offset + n)); sleep 3
      done
    done
  done
  log math-competition "$api?dataset=EleutherAI/hendrycks_math@$revision" "$dir/rows.jsonl"
}

# School-level maths categories of English Wikipedia (members only, no subcategories).
CATEGORIES=(
  "Elementary algebra" "Elementary arithmetic" "Polynomials" "Equations" "Fractions (mathematics)"
  "Exponentials" "Logarithms" "Trigonometry" "Angle" "Elementary geometry" "Triangle geometry"
  "Differential calculus" "Integral calculus" "Limits (mathematics)" "Mathematical series"
  "Inequalities" "Sequences and series" "Elementary special functions" "Means" "Summary statistics"
  "Probability distributions" "Mathematical identities" "Theorems in algebra" "Quadratic forms"
  "Kinematics" "Classical mechanics" "Electrostatics" "Equations of physics" "Circles" "Area"
)

wikipedia() {
  local dir=$RAW/wikipedia; mkdir -p "$dir"
  local api=https://en.wikipedia.org/w/api.php
  : > "$dir/pages.jsonl"
  for c in "${CATEGORIES[@]}"; do
    local cont=""
    while :; do
      local page
      page=$(get -G "$api" --data-urlencode "action=query" --data-urlencode "format=json" \
        --data-urlencode "formatversion=2" --data-urlencode "generator=categorymembers" \
        --data-urlencode "gcmtitle=Category:$c" --data-urlencode "gcmnamespace=0" \
        --data-urlencode "gcmlimit=50" --data-urlencode "prop=revisions" \
        --data-urlencode "rvprop=ids|content" --data-urlencode "rvslots=main" \
        ${cont:+--data-urlencode "gcmcontinue=$cont"})
      jq -c --arg c "$c" '.query.pages[]? | select(.revisions) | {category: $c, title, revid: .revisions[0].revid, text: .revisions[0].slots.main.content}' <<<"$page" >> "$dir/pages.jsonl"
      cont=$(jq -r '.continue.gcmcontinue // empty' <<<"$page")
      [ -n "$cont" ] || break
      sleep 1
    done
  done
  # The same article can sit in several categories: keep one revision each.
  jq -sc 'unique_by(.title)[]' "$dir/pages.jsonl" > "$dir/pages.unique.jsonl"
  mv "$dir/pages.unique.jsonl" "$dir/pages.jsonl"
  log wikipedia "$api (categories: ${#CATEGORIES[@]}, revisions in file)" "$dir/pages.jsonl"
}

# First editions under CC BY 4.0: the last commits before the repositories
# switched to the second editions (CC BY-NC-SA 4.0). Every collection at these
# commits states CC BY 4.0; `textbooks` checks it again and stops otherwise.
BOOKS=(
  "osbooks-college-algebra-bundle b32463c3eed4f25be9b91e74c014c57ddc865a3d"
  "osbooks-prealgebra-bundle 5558c090247066bc2cd28a0db5a1ea9e9f1a2e92"
)

textbooks() {
  local dir=$RAW/textbooks; mkdir -p "$dir"
  for entry in "${BOOKS[@]}"; do
    read -r repo commit <<<"$entry"
    local clone=$dir/$repo
    if [ ! -d "$clone/.git" ]; then
      git clone -q --filter=blob:none --no-checkout "https://github.com/openstax/$repo.git" "$clone"
    fi
    git -C "$clone" sparse-checkout set --no-cone '/collections/' '/modules/*/index.cnxml'
    git -C "$clone" checkout -q "$commit"
    for c in "$clone"/collections/*.xml; do
      grep -q 'creativecommons.org/licenses/by/4.0/' "$c" || { echo "$c: not CC BY 4.0" >&2; exit 1; }
    done
    # Modules state no licence of their own; one that does must state CC BY 4.0.
    local other; other=$(grep -l 'md:license' "$clone"/modules/*/index.cnxml | xargs -r grep -L 'creativecommons.org/licenses/by/4.0/' | grep -c . || true)
    [ "$other" -eq 0 ] || { echo "$repo: $other modules with another licence" >&2; exit 1; }
    # Only the modules that the CC BY collections use.
    local used=$dir/$repo.cc-by; /bin/rm -rf "$used"; mkdir -p "$used"
    grep -ho 'document="m[0-9]*"' "$clone"/collections/*.xml | sed 's/document="\(.*\)"/\1/' | sort -u | while read -r m; do
      if [ -e "$clone/modules/$m/index.cnxml" ]; then
        ln -s "$(realpath "$clone/modules/$m/index.cnxml")" "$used/$m.cnxml"
      fi
    done
    printf '%s\t%s\t%s\n' "$(date -u +%FT%TZ)" "https://github.com/openstax/$repo/tree/$commit" "collections CC BY 4.0, $(ls "$used" | wc -l) modules used" >> "$dir/FETCH.tsv"
  done
}

# Papers listed by the arXiv OAI-PMH interface whose licence is CC BY 4.0 or
# CC0, in school-adjacent categories, sources fetched at most one per 3 s.
ARXIV_CATEGORIES='math[.](HO|GM|CA|NT)'
ARXIV_LIMIT=${ARXIV_LIMIT:-300}
ARXIV_FROM=${ARXIV_FROM:-2023-01-01}

arxiv() {
  local dir=$RAW/arxiv; mkdir -p "$dir/src"
  local oai=https://oaipmh.arxiv.org/oai
  if [ ! -s "$dir/list.tsv" ]; then
    local token="" n=0
    : > "$dir/records.xml"
    while :; do
      local page
      if [ -z "$token" ]; then
        page=$(get "$oai?verb=ListRecords&metadataPrefix=arXiv&set=math&from=$ARXIV_FROM")
      else
        page=$(get -G "$oai" --data-urlencode "verb=ListRecords" --data-urlencode "resumptionToken=$token")
      fi
      printf '%s\n' "$page" >> "$dir/records.xml"
      token=$(grep -o '<resumptionToken[^>]*>[^<]*' <<<"$page" | sed 's/.*>//' || true)
      n=$((n + 1))
      # A few pages give far more candidates than the limit.
      [ -n "$token" ] && [ $n -lt 12 ] || break
      sleep 5
    done
    awk -v RS='</record>' -v cats="$ARXIV_CATEGORIES" '
      { if (!match($0, /<id>[^<]*<\/id>/)) next; id = substr($0, RSTART + 4, RLENGTH - 9) }
      { lic = ""; if (match($0, /<license>[^<]*<\/license>/)) lic = substr($0, RSTART + 9, RLENGTH - 19) }
      { cat = ""; if (match($0, /<categories>[^<]*<\/categories>/)) cat = substr($0, RSTART + 12, RLENGTH - 25) }
      lic ~ /licenses\/by\/4\.0|publicdomain\/zero\/1\.0/ && cat ~ cats { print id "\t" lic "\t" cat }
    ' "$dir/records.xml" | sort -u | head -n "$ARXIV_LIMIT" > "$dir/list.tsv"
  fi
  while IFS=$'\t' read -r id lic cat; do
    local f=$dir/src/${id//\//_}
    [ -e "$f.done" ] && continue
    get -o "$f.download" "https://arxiv.org/e-print/$id" || { sleep 3; continue; }
    mkdir -p "$f"
    if tar -tzf "$f.download" > /dev/null 2>&1; then
      tar -xzf "$f.download" -C "$f" --wildcards '*.tex' 2>/dev/null || true
    elif gzip -t "$f.download" 2>/dev/null; then
      gzip -dc "$f.download" > "$f/main.tex"
    fi
    printf '%s\t%s\t%s\t%s\n' "$(date -u +%FT%TZ)" "https://arxiv.org/abs/$id" "$lic" "$(sha256sum "$f.download" | cut -d' ' -f1)" >> "$dir/FETCH.tsv"
    /bin/rm -f "$f.download"; touch "$f.done"
    sleep 3
  done < "$dir/list.tsv"
}

qa() {
  local dir=$RAW/qa-2024-04; mkdir -p "$dir"
  local url=https://archive.org/download/stackexchange_20240402/math.stackexchange.com.7z
  [ -s "$dir/dump.7z" ] || get -C - -o "$dir/dump.7z" "$url"
  local want; want=$(get https://archive.org/metadata/stackexchange_20240402 | jq -r '.files[] | select(.name=="math.stackexchange.com.7z") | .md5')
  [ "$(md5sum "$dir/dump.7z" | cut -d' ' -f1)" = "$want" ] || { echo "dump.7z: MD5 differs from the archive" >&2; exit 1; }
  log qa-2024-04 "$url" "$dir/dump.7z"
}

grammar() {
  local dir=$RAW/grammar; mkdir -p "$dir"
  cp "$GRAMMAR_INDEX" "$dir/index.jsonl"
  log grammar "$GRAMMAR_INDEX (inksynth math, seed 42, train split)" "$dir/index.jsonl"
}

candidates() {
  mkdir -p "$OUT/candidates"
  local x=$BIN/inkrec
  [ ! -s "$RAW/math-competition/rows.jsonl" ] || $x formula-extract jsonl-tex "$RAW/math-competition/rows.jsonl" "$OUT/candidates/math-competition.txt"
  [ ! -s "$RAW/wikipedia/pages.jsonl" ] || $x formula-extract jsonl-wikitext "$RAW/wikipedia/pages.jsonl" "$OUT/candidates/wikipedia.txt"
  if [ -d "$RAW/textbooks" ]; then
    : > "$OUT/candidates/textbooks.txt"
    for repo in "$RAW"/textbooks/*.cc-by; do
      $x formula-extract mathml "$repo" "$OUT/candidates/textbooks.part.txt"
      cat "$OUT/candidates/textbooks.part.txt" >> "$OUT/candidates/textbooks.txt"
    done
    /bin/rm -f "$OUT/candidates/textbooks.part.txt"
  fi
  [ ! -d "$RAW/arxiv/src" ] || $x formula-extract tex "$RAW/arxiv/src" "$OUT/candidates/arxiv.txt"
  if [ -s "$RAW/qa-2024-04/dump.7z" ]; then
    # The archived Posts.xml is UTF-16LE with a byte order mark; inkrec decodes it.
    7z e -so "$RAW/qa-2024-04/dump.7z" Posts.xml | $x formula-extract se-posts - "$OUT/candidates/qa.txt"
  fi
  [ ! -s "$RAW/grammar/index.jsonl" ] || $x formula-extract jsonl-latex "$RAW/grammar/index.jsonl" "$OUT/candidates/grammar.txt"
}

case "${1:-}" in
  math | wikipedia | textbooks | arxiv | qa | grammar | candidates) "$1" ;;
  *) sed -n '2,13p' "$0"; exit 1 ;;
esac
