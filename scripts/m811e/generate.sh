#!/usr/bin/env bash
# M8.11e: generate the synthetic corpus of data/synth/math-m811e.toml and its
# pair features on HOST, a host that receives synthetic data only. Nothing
# private is copied: the stage is `git archive HEAD` of a clean checkout,
# with ink and archive files removed. The remote work is
# scripts/m811e/generate-remote.sh (nice 19, THREADS build jobs, default 4,
# memory pause). Fetch and delete with fetch-generated.sh.
# Usage: scripts/m811e/generate.sh HOST [THREADS]
set -euo pipefail
[ $# -ge 1 ] || { sed -n 2,8p "$0" >&2; exit 2; }
host=$1 threads=${2:-4}
case $threads in [1-9]|10) ;; *) echo "THREADS must be 1..10" >&2; exit 2 ;; esac
here=$(cd "$(dirname "$0")/../.." && pwd)
git -C "$here" diff --quiet HEAD || { echo "commit first: the corpus must come from a clean HEAD" >&2; exit 1; }
commit=$(git -C "$here" rev-parse HEAD)
work=inkcommons-m811e-gen
ssh -o BatchMode=yes "$host" "test ! -e ~/$work" || { echo "~/$work exists on $host" >&2; exit 1; }
git -C "$here" archive HEAD | ssh -o BatchMode=yes "$host" \
  "mkdir -p ~/$work/repo && tar -x -C ~/$work/repo && find ~/$work/repo \( -name '*.inkml' -o -name '*.zip' \) -delete && echo $commit > ~/$work/COMMIT"
ssh -o BatchMode=yes "$host" "cd ~/$work/repo && THREADS=$threads setsid nohup bash scripts/m811e/generate-remote.sh > ~/$work/run.log 2>&1 < /dev/null &"
echo "started on $host at $commit; poll: ssh $host cat ~/$work/status ~/$work/run.log"
echo "then: scripts/m811e/fetch-generated.sh $host LOCAL"
