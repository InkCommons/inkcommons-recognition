#!/usr/bin/env bash
# M2.8: copy the outputs back from GEEKR9 and verify them.
# Usage: scripts/m28/fetch.sh HOST LOCAL_OUT
#   HOST       ssh name of GEEKR9
#   LOCAL_OUT  new local directory (for example models/m28)
# Requires ~/inkcommons-m28/done and models/m28/outputs.sha256 written by
# run.sh, checks every file with sha256sum -c and writes LOCAL_OUT/verified.
# Cleanup is a separate step (cleanup.sh), only after this succeeds.
set -euo pipefail
[ $# = 2 ] || { sed -n 2,8p "$0" >&2; exit 2; }
host=$1 out=$2
ssh "$host" 'test -e ~/inkcommons-m28/done && test -s ~/inkcommons-m28/repo/models/m28/outputs.sha256' ||
  { echo "run not finished or no output hashes" >&2; exit 1; }
mkdir "$out"
rsync -a "$host:inkcommons-m28/repo/models/m28/" "$out/"
mkdir "$out/remote"
for f in pids platform.log progress.log memory-kib.log watch.log run.log; do
  rsync -a "$host:inkcommons-m28/$f" "$out/remote/" 2>/dev/null || true
done
(cd "$out" && sha256sum --quiet -c outputs.sha256)
sha256sum "$out/outputs.sha256" > "$out/verified"
echo "verified $(wc -l < "$out/outputs.sha256") files in $out"
