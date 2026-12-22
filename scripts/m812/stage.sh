#!/usr/bin/env bash
# M8.12: stage the remote work directory locally (eval/thresholds/m8.12.toml).
# Nothing here touches the remote host; README.md gives the transfer and
# launch steps.
# Usage: scripts/m812/stage.sh STAGE V2 C1 REPLAY REAL INIT
#        scripts/m812/stage.sh --order STAGE ORDER C1 REPLAY REAL INIT
#   V2      M8.12 synthetic pair features (math-m812-pairs, grammar 3, v2)
#   C1      c1's synthetic pair features (math-m812-c1-pairs, grammar 1, v1)
#   REPLAY  M8.11d's old-layout features (math-realism-v1-pairs, manifest
#           9c5867ad...)
#   REAL    pair features of the augmented, aligned real sessions (v1)
#   INIT    the M8.11d r05 models (models/m8.11d/r05), seeds 7, 8 and 9
#   ORDER   (second stage, amendment 1) the order corpus's pair features
#           (math-m812-order-pairs): staged as features/order with replay,
#           real and init, and jobs-order.tsv as the jobs; C1 is only
#           compared, not copied. Run after the first stage is fetched and
#           cleaned up: the two stages together would exceed 3 GB.
# Copies `git archive HEAD` to STAGE/repo without any ink file, the features
# to STAGE/features/{v2,c1,replay,real} (the real manifest's `corpus` path is
# replaced by a generic name; only the train split of replay and real), the
# init models to STAGE/init, the jobs list, the watcher and
# STAGE/inputs.sha256. Only features are staged: never ink, never a
# capture. Refuses any ink or archive file, any private path and a stage
# above 3 GB.
set -euo pipefail
wave=main
[ "${1:-}" = --order ] && { wave=order; shift; }
[ $# = 6 ] || { sed -n 2,24p "$0" >&2; exit 2; }
stage=$1 v2=$2 c1=$3 replay=$4 real=$5 init=$6
here=$(cd "$(dirname "$0")/../.." && pwd)
git -C "$here" diff --quiet HEAD || { echo "commit first: the run must use a clean HEAD" >&2; exit 1; }
commit=$(git -C "$here" rev-parse HEAD)
engine=$(grep -o 'inkcommons-cursive", rev = "[0-9a-f]*' "$here/Cargo.toml" | grep -o '[0-9a-f]*$')
m() { jq -r "$2" "$1/manifest.json"; }
[ "$(m "$v2" .grammar)" = inksynth-math-3 ] && [ "$(m "$v2" .vocabulary)" = inkcommons-math/2 ] ||
  { echo "$v2 is not a grammar 3, vocabulary v2 feature set" >&2; exit 1; }
[ "$(m "$c1" .grammar)" = inksynth-math-1 ] && [ "$(m "$c1" .vocabulary)" = inkcommons-math/1 ] ||
  { echo "$c1 is not a grammar 1, vocabulary v1 feature set" >&2; exit 1; }
if [ $wave = order ]; then
  [ "$(basename "$(m "$v2" .corpus)")" = math-m812-order ] ||
    { echo "$v2 is not the order corpus's feature set" >&2; exit 1; }
fi
for d in "$v2" "$c1"; do
  [ "$(m "$d" .engine_commit)" = "$engine" ] || { echo "$d was not drawn by the pinned engine $engine" >&2; exit 1; }
done
want=9c5867ad6b2e50b6ea9160e0af5d96d6329a5254c9c2c8672c018eecdda35e08
[ "$(sha256sum "$replay/manifest.json" | cut -d' ' -f1)" = "$want" ] ||
  { echo "$replay is not the M8.11d feature set (manifest 9c5867ad...)" >&2; exit 1; }
# The v1 sets (c1, replay, real) share every field; v2 extends their classes.
for d in "$replay" "$real"; do
  for k in features features_version vocabulary pair_labels classes pair_values context_values; do
    [ "$(jq -c ".$k" "$c1/manifest.json")" = "$(jq -c ".$k" "$d/manifest.json")" ] ||
      { echo "$d differs from the c1 features on $k" >&2; exit 1; }
  done
done
for k in features features_version pair_labels pair_values context_values; do
  [ "$(jq -c ".$k" "$c1/manifest.json")" = "$(jq -c ".$k" "$v2/manifest.json")" ] ||
    { echo "v2 features differ from the v1 ones on $k" >&2; exit 1; }
done
n1=$(jq '.classes | length' "$c1/manifest.json")
[ "$(jq -c ".classes[:$n1]" "$v2/manifest.json")" = "$(jq -c .classes "$c1/manifest.json")" ] ||
  { echo "v1 classes are not a prefix of the v2 classes" >&2; exit 1; }
mkdir "$stage"
stage=$(cd "$stage" && pwd)
if [ $wave = order ]; then
  mkdir -p "$stage/repo" "$stage/features"/{order,replay,real}
  sets=(order) jobs=jobs-order.tsv
  order=$v2
else
  mkdir -p "$stage/repo" "$stage/features"/{v2,c1,replay,real}
  sets=(v2 c1) jobs=jobs.tsv
fi
git -C "$here" archive HEAD | tar -x -C "$stage/repo"
# Training reads features only: drop the committed test fixtures (ink files
# and capture zips) too, so that the stage holds no ink at all.
find "$stage/repo" \( -name '*.inkml' -o -name '*.zip' \) -delete
# Synthetic training sets: every split (the trainer logs valid and test).
for a in "${sets[@]}"; do
  src=${!a}
  cp "$src"/manifest.json "$src"/{train,valid,test}.* "$stage/features/$a/"
done
cp "$replay"/manifest.json "$replay"/train.* "$stage/features/replay/"
cp "$real"/train.* "$stage/features/real/"
jq '.corpus = "m8.12-real-augmented"' "$real/manifest.json" > "$stage/features/real/manifest.json"
for s in 7 8 9; do
  for k in pairs context; do
    mkdir -p "$stage/init/$s/$k"
    cp "$init/$s/$k/"* "$stage/init/$s/$k/"
  done
done
rm -rf "$stage"/init/*/*/eval
cp "$here/scripts/m812/$jobs" "$stage/jobs.tsv"
cp "$here/scripts/m812/watch.sh" "$stage/"
echo "$commit" > "$stage/COMMIT"
! find "$stage" \( -name '*.inkml' -o -name '*.zip' -o -name '*.jsonl' -o -name 'latex.tsv' \) -print -quit | grep -q . ||
  { echo "ink, archive, index or reading staged" >&2; exit 1; }
(cd "$stage" && find . -type f ! -name inputs.sha256 -print0 | sort -z | xargs -0 sha256sum) > "$stage/inputs.sha256"
! grep -rIl -e inkcommons-private -e /captures/ -e "$HOME" "$stage/features" "$stage/init" "$stage/inputs.sha256" |
  grep -q . || { echo "private path staged" >&2; exit 1; }
kib=$(du -sk "$stage" | cut -f1)
(( kib <= 3 * 1000 * 1000 )) || { echo "stage is $kib KiB, above 3 GB" >&2; exit 1; }
echo "$(wc -l < "$stage/inputs.sha256") files, $(du -sh "$stage" | cut -f1), commit $commit"
