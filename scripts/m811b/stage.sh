#!/usr/bin/env bash
# M8.11b: stage the remote work directory locally. Nothing here touches the
# remote host; README.md gives the transfer and launch steps.
# Usage: scripts/m811b/stage.sh STAGE
# Builds inksynth and inkrec in release mode from the clean HEAD and copies
# them to STAGE/bin (the remote host generates the synthetic corpora), copies
# `git archive HEAD` to STAGE/repo without any ink file, the jobs list, the
# watcher and STAGE/inputs.sha256. Refuses any ink file, any private path
# and a stage above 3 GB.
set -euo pipefail
[ $# = 1 ] || { sed -n 2,9p "$0" >&2; exit 2; }
stage=$1
here=$(cd "$(dirname "$0")/../.." && pwd)
git -C "$here" diff --quiet HEAD || { echo "commit first: the run must use a clean HEAD" >&2; exit 1; }
commit=$(git -C "$here" rev-parse HEAD)
mkdir "$stage"
stage=$(cd "$stage" && pwd)
mkdir "$stage/repo" "$stage/bin"
git -C "$here" archive HEAD | tar -x -C "$stage/repo"
# The generators and models read no real ink: drop the committed synthetic
# test fixtures too, so that the stage holds no ink file at all.
find "$stage/repo" -name '*.inkml' -delete
# Build from the archive, so the binaries match the commit exactly.
target=${CARGO_TARGET_DIR:-$here/target}
(cd "$stage/repo" && CARGO_TARGET_DIR=$target cargo build --quiet --locked --release \
  -p inkcommons-synth -p inkcommons-eval)
cp "$target/release/inksynth" "$target/release/inkrec" "$stage/bin/"
cp "$here/scripts/m811b/jobs.tsv" "$here/scripts/m811b/watch.sh" "$stage/"
echo "$commit" > "$stage/COMMIT"
! find "$stage" -name '*.inkml' -print -quit | grep -q . || { echo "ink staged" >&2; exit 1; }
(cd "$stage" && find . -type f ! -name inputs.sha256 -print0 | sort -z | xargs -0 sha256sum) > "$stage/inputs.sha256"
! grep -q -e inkcommons-private -e /captures/ -e volunteer "$stage/inputs.sha256" || { echo "private path staged" >&2; exit 1; }
kib=$(du -sk "$stage" | cut -f1)
(( kib <= 3 * 1000 * 1000 )) || { echo "stage is $kib KiB, above 3 GB" >&2; exit 1; }
echo "$(wc -l < "$stage/inputs.sha256") files, $(du -sh "$stage" | cut -f1), commit $commit"
