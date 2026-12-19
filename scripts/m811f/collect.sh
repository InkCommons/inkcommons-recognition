#!/usr/bin/env bash
# M8.11f: copy finished outputs back from HOST and check them: run.json,
# train.log and samples.txt of each variant, checked against
# outputs.sha256 once the run has finished (the fine-tuned weights stay
# remote and are deleted by cleanup.sh). Also copies the logs.
# Usage: scripts/m811f/collect.sh HOST [LOCAL_DIR=models/m8.11f]
set -euo pipefail
host=$1 local=${2:-models/m8.11f}
remote=latex-prior/repo/models/m8.11f
mkdir -p "$local"
for f in progress.log watch.log platform.log outputs.sha256 memory.log run.out; do
  ssh -o BatchMode=yes "$host" "cat latex-prior/$f 2>/dev/null" > "$local/remote-$f" || true
done
for v in permissive bysa; do
  mkdir -p "$local/$v"
  for f in run.json train.log samples.txt; do
    rsync -a "$host:$remote/$v/$f" "$local/$v/$f" 2>/dev/null || true
  done
  rsync -a "$host:$remote/$v.log" "$local/$v.log" 2>/dev/null || true
done
if [ -s "$local/remote-outputs.sha256" ]; then
  (cd "$local" && grep -E '(run.json|train.log|samples.txt)$' remote-outputs.sha256 | sha256sum -c --quiet) &&
    echo "outputs checked against outputs.sha256"
fi
