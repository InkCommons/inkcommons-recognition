#!/usr/bin/env bash
# M8.11f: stage the remote work directory locally. Nothing here touches the
# remote host; README.md gives the transfer and launch steps.
# Usage: scripts/m811f/stage.sh STAGE PERMISSIVE BYSA
#   PERMISSIVE  canonical formulas of the permissive sources, one per line
#   BYSA        canonical formulas of every accepted source, CC BY-SA included
# Copies `git archive HEAD` to STAGE/repo without any ink file, the two
# corpora to STAGE/corpus/{permissive,bysa}.txt, the watcher, COMMIT and
# STAGE/inputs.sha256. Only public formula text is staged. Refuses ink,
# archives and a stage above 3 GB.
set -euo pipefail
[ $# = 3 ] || { sed -n 2,10p "$0" >&2; exit 2; }
stage=$1 permissive=$2 bysa=$3
here=$(cd "$(dirname "$0")/../.." && pwd)
git -C "$here" diff --quiet HEAD || { echo "commit first: the run must use a clean HEAD" >&2; exit 1; }
mkdir "$stage"
stage=$(cd "$stage" && pwd)
mkdir -p "$stage/repo" "$stage/corpus"
git -C "$here" archive HEAD | tar -x -C "$stage/repo"
find "$stage/repo" \( -name '*.inkml' -o -name '*.zip' \) -delete
cp "$permissive" "$stage/corpus/permissive.txt"
cp "$bysa" "$stage/corpus/bysa.txt"
cp "$here/scripts/m811f/watch.sh" "$stage/watch.sh"
git -C "$here" rev-parse HEAD > "$stage/COMMIT"
(cd "$stage" && find corpus repo -type f -print0 | sort -z | xargs -0 sha256sum) > "$stage/inputs.sha256"
size=$(du -sb "$stage" | cut -f1)
(( size < 3 * 1024 ** 3 )) || { echo "stage is $size bytes, above 3 GB" >&2; exit 1; }
echo "$stage: $(du -sh "$stage" | cut -f1), corpora $(wc -l < "$stage/corpus/permissive.txt") and $(wc -l < "$stage/corpus/bysa.txt") lines"
