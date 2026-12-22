#!/usr/bin/env bash
# M2.10: copy the finished models, their run.json and logs, the guard scores
# and the remote logs back from HOST. Safe to run at any time: a job counts
# as finished when its final model.safetensors exists. Never copies the
# writer directory or any ink.
# Usage: scripts/m210/fetch.sh HOST [LOCAL_DIR=models/m2.10]
set -euo pipefail
host=$1 local=${2:-models/m2.10}
remote=inkcommons-m210/repo
mkdir -p "$local"
mapfile -t done < <(ssh -o BatchMode=yes "$host" \
  "cd $remote/models/m2.10 2>/dev/null && find . -mindepth 3 -maxdepth 3 -name model.safetensors -printf '%h\n'" | sort)
for d in "${done[@]}"; do
  d=${d#./}
  [ -e "$local/$d/model.safetensors" ] && continue
  mkdir -p "$local/$(dirname "$d")"
  rsync -a --exclude '*.inkml' "$host:$remote/models/m2.10/$d" "$local/$(dirname "$d")/"
  rsync -a "$host:$remote/models/m2.10/$d.log" "$local/$d.log" 2>/dev/null || true
  echo "fetched $d $(sha256sum "$local/$d/model.safetensors" | cut -c1-16)"
done
rsync -a --include '*/' --include 'cer.tsv' --exclude '*' "$host:$remote/scores/" "$local/scores/" 2>/dev/null || true
for f in progress.log watch.log platform.log outputs.sha256 pids memory.log WRITER; do
  ssh -o BatchMode=yes "$host" "cat inkcommons-m210/$f 2>/dev/null" > "$local/remote-$f" || true
done
if [ -s "$local/remote-outputs.sha256" ]; then
  (cd "$local" && sha256sum --quiet -c remote-outputs.sha256) && echo "outputs verified"
fi
