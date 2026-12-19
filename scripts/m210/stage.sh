#!/usr/bin/env bash
# M2.10: stage the WULFENIX work directory locally. Nothing here touches the
# remote host; README.md gives the transfer and launch steps.
# Usage: scripts/m210/stage.sh STAGE WRITER BASE MAIN_CHECKOUT
#   STAGE          new local directory, copied as is to ~/inkcommons-m210
#   WRITER         the writer directory of scripts/m210/writer.sh (private)
#   BASE           the m2.9-preview bundle (model.safetensors a9fca0f8…)
#   MAIN_CHECKOUT  checkout holding data/generated/m24c/nluk.txt and the
#                  approved PluColl NLUK corpus (data/generated/plucoll)
# Copies a clean clone of HEAD to STAGE/repo (with the tested
# ml/Manifest.toml), nluk.txt and PluColl into its data/generated, the base
# model to STAGE/base, the writer directory to STAGE/writer, the jobs list
# and the watcher, then writes STAGE/inputs.sha256 and STAGE/WRITER (counts
# only). The synthetic corpora are generated on the host by run.sh. Refuses
# a writer directory with a held-out line sample, any private path in the
# staged text files and a stage above 3 GB.
set -euo pipefail
[ $# = 4 ] || { sed -n 2,16p "$0" >&2; exit 2; }
stage=$1 writer=$2 base=$3 main=$4
here=$(cd "$(dirname "$0")/../.." && pwd)
git -C "$here" diff --quiet HEAD || { echo "commit first: the run must use a clean HEAD" >&2; exit 1; }
commit=$(git -C "$here" rev-parse HEAD)
[ "$(sha256sum "$base/model.safetensors" | cut -c1-16)" = a9fca0f86f48871a ] ||
  { echo "$base is not the m2.9-preview bundle" >&2; exit 1; }
[ -f "$writer/refs.tsv" ] || { echo "$writer has no refs.tsv" >&2; exit 1; }
! grep -lq -e inkcommons-line-heldout "$writer"/*.inkml || { echo "held-out line ink in $writer" >&2; exit 1; }
n=$(wc -l < "$writer/refs.tsv")
[ "$(find "$writer" -name '*.inkml' | wc -l)" = "$n" ] || { echo "$writer: refs and ink differ" >&2; exit 1; }
mkdir "$stage"
stage=$(cd "$stage" && pwd)
git clone --quiet --no-hardlinks "$here" "$stage/repo"
git -C "$stage/repo" checkout --quiet --detach "$commit"
git -C "$stage/repo" remote remove origin
cp "$here/ml/Manifest.toml" "$stage/repo/ml/Manifest.toml"
mkdir -p "$stage/repo/data/generated/m24c" "$stage/base" "$stage/writer"
cp "$main/data/generated/m24c/nluk.txt" "$stage/repo/data/generated/m24c/"
rsync -a "$main/data/generated/plucoll/" "$stage/repo/data/generated/plucoll/"
cp "$base/model.safetensors" "$base/model.alphabet.txt" "$stage/base/"
cp "$writer"/refs.tsv "$writer"/*.inkml "$stage/writer/"
cp "$here/scripts/m210/jobs.tsv" "$here/scripts/m210/watch.sh" "$here/scripts/m210/env.sh" "$stage/"
echo "$commit" > "$stage/COMMIT"
echo "$n writer samples" > "$stage/WRITER"
(cd "$stage" && find . -path ./repo/.git -prune -o -type f ! -name inputs.sha256 -print0 | sort -z |
  xargs -0 sha256sum) > "$stage/inputs.sha256"
! grep -rIl -e inkcommons-private -e /captures/ -e "$HOME" "$stage/writer" "$stage/base" "$stage/inputs.sha256" \
  "$stage/repo/data/generated" | grep -q . || { echo "private path staged" >&2; exit 1; }
kib=$(du -sk "$stage" | cut -f1)
(( kib <= 3 * 1000 * 1000 )) || { echo "stage is $kib KiB, above 3 GB" >&2; exit 1; }
echo "$(wc -l < "$stage/inputs.sha256") files, $(du -sh "$stage" | cut -f1), $n writer samples, commit $commit"
