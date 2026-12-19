#!/usr/bin/env bash
# M8.11e: copy finished models back from HOST and check them. Safe to run at
# any time: a model counts as finished when its run.json exists, and its
# weights must match the model_sha256 in that run.json. Partial outputs stay
# remote.
# Usage: scripts/m811e/fetch.sh HOST [LOCAL_DIR=models/m8.11e]
set -euo pipefail
host=$1 local=${2:-models/m8.11e}
remote=inkcommons-m811e/repo/models/m8.11e
mapfile -t done < <(ssh -o BatchMode=yes "$host" "cd $remote 2>/dev/null && find . -name run.json -printf '%h\n'" | sort)
for d in "${done[@]}"; do
  d=${d#./}
  [ -e "$local/$d/run.json" ] && continue
  mkdir -p "$local/$(dirname "$d")"
  rsync -a "$host:$remote/$d" "$local/$(dirname "$d")/"
  rsync -a "$host:$remote/$d.log" "$local/$d.log" 2>/dev/null || true
  for f in "$local/$d"/*.safetensors; do
    want=$(jq -r .model_sha256 "$local/$d/run.json")
    got=$(sha256sum "$f" | cut -d' ' -f1)
    [ "$want" = "$got" ] || { echo "hash mismatch: $f" >&2; rm -rf "${local:?}/$d"; exit 1; }
  done
  echo "fetched $d $(jq -r .model_sha256 "$local/$d/run.json" | cut -c1-16)"
done
for f in progress.log watch.log platform.log outputs.sha256 pids; do
  ssh -o BatchMode=yes "$host" "cat inkcommons-m811e/$f 2>/dev/null" > "$local/remote-$f" || true
done
