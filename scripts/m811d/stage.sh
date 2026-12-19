#!/usr/bin/env bash
# M8.11d: stage the remote work directory locally. Nothing here touches the
# remote host; README.md gives the transfer and launch steps.
# Usage: scripts/m811d/stage.sh STAGE SYNTHETIC REAL INIT
#   SYNTHETIC  arm A pair features (math-realism-v1-pairs, manifest 9c5867ad…)
#   REAL       pair features of the augmented, aligned real capture
#   INIT       the M8.11 arm A models (models/m8.11/a), seeds 7, 8 and 9
# Copies `git archive HEAD` to STAGE/repo without any ink file, the features
# to STAGE/features/{synthetic,real} (the real manifest's `corpus` path is
# replaced by a generic name), the init models to STAGE/init, the jobs list,
# the watcher and STAGE/inputs.sha256. Only features are staged: never ink,
# never a capture. Refuses any ink or archive file, any private path and a
# stage above 3 GB.
set -euo pipefail
[ $# = 4 ] || { sed -n 2,13p "$0" >&2; exit 2; }
stage=$1 synthetic=$2 real=$3 init=$4
here=$(cd "$(dirname "$0")/../.." && pwd)
git -C "$here" diff --quiet HEAD || { echo "commit first: the run must use a clean HEAD" >&2; exit 1; }
commit=$(git -C "$here" rev-parse HEAD)
want=9c5867ad6b2e50b6ea9160e0af5d96d6329a5254c9c2c8672c018eecdda35e08
[ "$(sha256sum "$synthetic/manifest.json" | cut -d' ' -f1)" = "$want" ] ||
  { echo "$synthetic is not the arm A feature set" >&2; exit 1; }
for k in features features_version vocabulary pair_labels classes pair_values context_values; do
  [ "$(jq -c ".$k" "$synthetic/manifest.json")" = "$(jq -c ".$k" "$real/manifest.json")" ] ||
    { echo "real features differ from the synthetic ones on $k" >&2; exit 1; }
done
mkdir "$stage"
stage=$(cd "$stage" && pwd)
mkdir -p "$stage/repo" "$stage/features/synthetic" "$stage/features/real"
git -C "$here" archive HEAD | tar -x -C "$stage/repo"
# Training reads features only: drop the committed test fixtures (ink files
# and capture zips) too, so that the stage holds no ink at all.
find "$stage/repo" \( -name '*.inkml' -o -name '*.zip' \) -delete
# Synthetic: every split (the trainer logs valid and test metrics).
cp "$synthetic"/manifest.json "$synthetic"/{train,valid,test}.* "$stage/features/synthetic/"
cp "$real"/train.* "$stage/features/real/"
jq '.corpus = "m8.11d-real-augmented"' "$real/manifest.json" > "$stage/features/real/manifest.json"
for s in 7 8 9; do
  for k in pairs context; do
    mkdir -p "$stage/init/$s/$k"
    cp "$init/$s/$k/"* "$stage/init/$s/$k/"
  done
done
cp "$here/scripts/m811d/jobs.tsv" "$here/scripts/m811d/watch.sh" "$stage/"
echo "$commit" > "$stage/COMMIT"
! find "$stage" \( -name '*.inkml' -o -name '*.zip' -o -name '*.jsonl' \) -print -quit | grep -q . ||
  { echo "ink, archive or index staged" >&2; exit 1; }
(cd "$stage" && find . -type f ! -name inputs.sha256 -print0 | sort -z | xargs -0 sha256sum) > "$stage/inputs.sha256"
! grep -rIl -e inkcommons-private -e /captures/ -e "$HOME" "$stage/features" "$stage/init" "$stage/inputs.sha256" |
  grep -q . || { echo "private path staged" >&2; exit 1; }
kib=$(du -sk "$stage" | cut -f1)
(( kib <= 3 * 1000 * 1000 )) || { echo "stage is $kib KiB, above 3 GB" >&2; exit 1; }
echo "$(wc -l < "$stage/inputs.sha256") files, $(du -sh "$stage" | cut -f1), commit $commit"
