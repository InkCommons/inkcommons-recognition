#!/usr/bin/env bash
# M2.9: copy the outputs back from WULFENIX and verify them.
# Usage: scripts/m29/fetch.sh HOST LOCAL_OUT
#   HOST       ssh name of WULFENIX
#   LOCAL_OUT  local directory (for example models/m29); may already hold
#              the seeds copied by follow.sh
# Requires ~/inkcommons-m29/done and models/m29/outputs.sha256 written by
# run.sh, checks every file with sha256sum -c and writes LOCAL_OUT/verified.
# Cleanup is a separate step (cleanup.sh), only after this succeeds.
set -euo pipefail
[ $# = 2 ] || { sed -n 2,9p "$0" >&2; exit 2; }
host=$1 out=$2
ssh -o BatchMode=yes "$host" 'test -e ~/inkcommons-m29/done && test -s ~/inkcommons-m29/repo/models/m29/outputs.sha256' ||
  { echo "run not finished or no output hashes" >&2; exit 1; }
mkdir -p "$out/remote"
rsync -a "$host:inkcommons-m29/repo/models/m29/" "$out/"
for f in pids platform.log progress.log memory.log watch.log run.log watch.out COMMIT; do
  rsync -a "$host:inkcommons-m29/$f" "$out/remote/" 2>/dev/null || true
done
(cd "$out" && sha256sum --quiet -c outputs.sha256)
sha256sum "$out/outputs.sha256" > "$out/verified"
echo "verified $(wc -l < "$out/outputs.sha256") files in $out"
