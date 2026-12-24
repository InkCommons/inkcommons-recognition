#!/usr/bin/env bash
# M2.10: gather the maintainer's own word and Evaluate captures routed to
# training ("M2.10") into one writer directory for ml/scripts/writer_finetune.jl
# (refs.tsv `id<TAB>text` and one <id>.inkml per sample, downward Y as
# captured). Private: OUT must be outside the repository, under
# ~/inkcommons-private. Prints counts only, never a prompt.
#
#   scripts/m210/writer.sh OUT
#
# The captures must be listed in own_captures (inkinbox configuration):
# volunteer words (inkcommons-volunteer-words-v1) never train, and the list
# leaves their train routes out.
# Samples come from `inkinbox registry list --route train` (the current
# routes, exclusions applied), word captures only (`*-words-*`), never a
# held-out line capture (`*-line-*`). Each capture's ZIP must match the
# registry's zip_sha256 and its SHA256SUMS. Ids are neutral (c01-word-0001);
# the capture of each prefix is in OUT/../writer-captures.tsv, which never
# leaves the machine.
set -euo pipefail
out=${1:?usage: writer.sh OUT}
private=${INKCOMMONS_PRIVATE:-$HOME/inkcommons-private}
case $(realpath -m "$out") in "$(realpath "$private")"/*) ;; *) echo "OUT must be under $private" >&2; exit 1;; esac
[ -e "$out" ] && { echo "$out exists" >&2; exit 1; }
list=$(inkinbox registry list --route train)
# Writers who withdrew training (consent register, docs/data/requests.md):
# `registry list` already leaves their captures out; refuse if one shows up,
# and fail if this inkinbox cannot say (older than the register).
restricted=$(inkinbox consent restricted) || { echo "cannot read the restrictions of the consent register" >&2; exit 1; }
jq -e -s --slurpfile r <(printf '%s\n' "$restricted" | jq -c 'select(.zip_sha256)') \
  'map(select(.zip_sha256 as $s | $r | map(.zip_sha256) | index($s))) | length == 0' <<<"$list" >/dev/null ||
  { echo "a capture whose writer withdrew training is routed to training" >&2; exit 1; }
captures=$(jq -r 'select(.capture | test("-words-")) | .capture' <<<"$list" | sort -u)
[ -n "$captures" ] || { echo "no word capture routed to training" >&2; exit 1; }
jq -e -s 'map(select(.capture | test("-line-"))) | length == 0' <<<"$list" >/dev/null ||
  { echo "a held-out line capture is routed to training" >&2; exit 1; }
umask 077
mkdir -p "$out"
map=$(dirname "$out")/writer-captures.tsv
: > "$map"
tmp=$(mktemp -d)
trap '\rm -rf "$tmp"' EXIT
n=0 total=0
for c in $captures; do
  n=$((n + 1)); p=$(printf 'c%02d' "$n")
  dir=$private/captures/$c
  zip=$dir/$(awk 'NR == 1 {print $2}' "$dir/SHA256SUMS")
  sum=$(sha256sum "$zip" | cut -d' ' -f1)
  grep -q "^$sum " "$dir/SHA256SUMS" || { echo "$c: SHA256SUMS mismatch" >&2; exit 1; }
  jq -e -s --arg c "$c" --arg s "$sum" 'map(select(.capture == $c)) | all(.zip_sha256 == $s)' <<<"$list" >/dev/null ||
    { echo "$c: registry zip_sha256 mismatch" >&2; exit 1; }
  jq -e '.contributor.uses.training == true' <(unzip -p "$zip" manifest.json) >/dev/null ||
    { echo "$c: training not ticked" >&2; exit 1; }
  \rm -rf "$tmp/x"; mkdir "$tmp/x"; unzip -q "$zip" -d "$tmp/x"
  samples=$(jq -r --arg c "$c" 'select(.capture == $c) | .sample' <<<"$list")
  k=0
  for s in $samples; do
    [[ $s =~ ^word-[0-9]{4}$ ]] || { echo "$c: unexpected sample id" >&2; exit 1; }
    text=$(awk -F'\t' -v id="$s" '$1 == id {print $2}' "$tmp/x/refs.tsv")
    [ -n "$text" ] && [ -f "$tmp/x/$s.inkml" ] || { echo "$c $s: missing text or ink" >&2; exit 1; }
    # The French page shows number groups with U+202F, which the model's
    # alphabet lacks: the model writes groups with a plain space.
    text=${text//$'\u202f'/ }
    cp "$tmp/x/$s.inkml" "$out/$p-$s.inkml"
    printf '%s\t%s\n' "$p-$s" "$text" >> "$out/refs.tsv"
    k=$((k + 1))
  done
  printf '%s\t%s\t%s\t%d\n' "$p" "$c" "$sum" "$k" >> "$map"
  total=$((total + k))
  echo "$p: $k samples"
done
echo "$total samples from $n captures in $out"
