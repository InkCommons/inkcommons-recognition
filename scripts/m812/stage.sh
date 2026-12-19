#!/usr/bin/env bash
# M8.12: stage the remote training directory locally. Nothing here touches
# the remote host; README.md gives the transfer and launch steps.
# Usage: scripts/m812/stage.sh STAGE
# Copies `git archive HEAD` to STAGE/repo, the four pair feature directories
# of the trained arms (synthetic, no ink; `scripts/m8.12.sh corpora` makes
# them), the jobs list and STAGE/inputs.sha256. Refuses any ink file, any
# private path and a stage above 3 GB.
set -euo pipefail
[ $# = 1 ] || { sed -n 2,8p "$0" >&2; exit 2; }
stage=$1
here=$(cd "$(dirname "$0")/../.." && pwd)
git -C "$here" diff --quiet HEAD || { echo "commit first: the run must use a clean HEAD" >&2; exit 1; }
commit=$(git -C "$here" rev-parse HEAD)
g=data/generated
for a in o s d osd; do
  [ -e "$here/$g/math-m812-$a-v1-pairs/manifest.json" ] || { echo "missing $g/math-m812-$a-v1-pairs: run scripts/m8.12.sh corpora" >&2; exit 1; }
done
mkdir "$stage"
stage=$(cd "$stage" && pwd)
mkdir "$stage/repo"
git -C "$here" archive HEAD | tar -x -C "$stage/repo"
# Training reads no ink: drop the committed synthetic test fixtures too, so
# that the stage holds no ink file at all.
find "$stage/repo" -name '*.inkml' -delete
mkdir -p "$stage/repo/$g"
for a in o s d osd; do
  cp -a "$here/$g/math-m812-$a-v1-pairs" "$stage/repo/$g/"
done
cp "$here/scripts/m812/jobs.tsv" "$here/scripts/m812/watch.sh" "$stage/"
echo "$commit" > "$stage/COMMIT"
! find "$stage" -name '*.inkml' -print -quit | grep -q . || { echo "ink staged" >&2; exit 1; }
(cd "$stage" && find . -type f ! -name inputs.sha256 -print0 | sort -z | xargs -0 sha256sum) > "$stage/inputs.sha256"
! grep -q -e inkcommons-private -e /captures/ -e volunteer "$stage/inputs.sha256" || { echo "private path staged" >&2; exit 1; }
kib=$(du -sk "$stage" | cut -f1)
(( kib <= 3 * 1000 * 1000 )) || { echo "stage is $kib KiB, above 3 GB" >&2; exit 1; }
echo "$(wc -l < "$stage/inputs.sha256") files, $(du -sh "$stage" | cut -f1), commit $commit"
