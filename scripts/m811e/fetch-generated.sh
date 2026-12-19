#!/usr/bin/env bash
# M8.11e: fetch the corpus and features made by generate.sh from HOST to
# LOCAL, check them against the remote outputs.sha256, then delete the
# remote work directory and verify that it is gone.
# Usage: scripts/m811e/fetch-generated.sh HOST LOCAL
set -euo pipefail
host=$1 local=$2 work=inkcommons-m811e-gen
[ "$(ssh -o BatchMode=yes "$host" "cat ~/$work/status 2>/dev/null")" = ok ] || { echo "not finished on $host" >&2; exit 1; }
mkdir -p "$local"
rsync -a "$host:$work/repo/data/generated/math-m811e" "$host:$work/repo/data/generated/math-m811e-pairs" "$local/"
ssh -o BatchMode=yes "$host" "cat ~/$work/outputs.sha256" > "$local/math-m811e.outputs.sha256"
(cd "$local" && sha256sum --quiet -c math-m811e.outputs.sha256) || { echo "hash mismatch" >&2; exit 1; }
ssh -o BatchMode=yes "$host" "cat ~/$work/COMMIT ~/$work/watch.log 2>/dev/null; chmod -R u+w ~/$work && rm -rf ~/$work
  test ! -e ~/$work && echo 'remote work directory deleted'"
