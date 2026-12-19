#!/usr/bin/env bash
# M8.11: stage the remote training directory locally. Nothing here touches
# the remote host; README.md gives the transfer and launch steps.
# Usage: scripts/m811/stage.sh STAGE
# Copies `git archive HEAD` to STAGE/repo, the five feature directories the
# remaining jobs read (synthetic corpora and Detexify train/valid/test
# features, no ink), the jobs list and STAGE/inputs.sha256. Refuses any ink
# file and any private path.
set -euo pipefail
[ $# = 1 ] || { sed -n 2,8p "$0" >&2; exit 2; }
stage=$1
here=$(cd "$(dirname "$0")/../.." && pwd)
git -C "$here" diff --quiet HEAD || { echo "commit first: the run must use a clean HEAD" >&2; exit 1; }
commit=$(git -C "$here" rev-parse HEAD)
mkdir "$stage"
stage=$(cd "$stage" && pwd)
mkdir "$stage/repo"
git -C "$here" archive HEAD | tar -x -C "$stage/repo"
# Training reads no ink: drop the committed synthetic test fixtures too, so
# that the stage holds no ink file at all.
find "$stage/repo" -name '*.inkml' -delete
g=data/generated
for d in math-v1-pairs math-realism-v1-pairs detexify-v1-pairs math-v1-symbols detexify-v1-symbols; do
  mkdir -p "$stage/repo/$g"
  cp -a "$here/$g/$d" "$stage/repo/$g/$d"
done
cp "$here/scripts/m811/jobs.tsv" "$here/scripts/m811/watch.sh" "$stage/"
echo "$commit" > "$stage/COMMIT"
! find "$stage" -name '*.inkml' -print -quit | grep -q . || { echo "ink staged" >&2; exit 1; }
(cd "$stage" && find . -type f ! -name inputs.sha256 -print0 | sort -z | xargs -0 sha256sum) > "$stage/inputs.sha256"
! grep -q -e inkcommons-private -e /captures/ -e volunteer "$stage/inputs.sha256" || { echo "private path staged" >&2; exit 1; }
echo "$(wc -l < "$stage/inputs.sha256") files, $(du -sh "$stage" | cut -f1), commit $commit"
