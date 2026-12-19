#!/usr/bin/env bash
# M8.11e: copy the stage to HOST and start the watcher and the run. Another
# run on the host is coordinated by message beforehand (one at a time);
# OTHER_PIDS, a pid file of that run on HOST, makes this refuse (exit 3)
# while any of its processes lives. Also used to restart: what the remote
# work directory already holds (models) is kept.
# Usage: OTHER_PIDS=~/x/pids scripts/m811e/launch.sh HOST STAGE
set -euo pipefail
[ $# = 2 ] || { sed -n 2,7p "$0" >&2; exit 2; }
host=$1 stage=$2
[ -e "$stage/inputs.sha256" ] || { echo "no stage in $stage" >&2; exit 2; }
if [ -n "${OTHER_PIDS:-}" ]; then
  ssh -o BatchMode=yes "$host" "f=$OTHER_PIDS; [ -e \"\$f\" ] || exit 0
    for p in \$(awk '{ print \$2 }' \"\$f\"); do kill -0 \"\$p\" 2>/dev/null && exit 3; done; exit 0" ||
    { echo "another run has a live process on $host: not starting" >&2; exit 3; }
fi
ssh -o BatchMode=yes "$host" 'w=~/inkcommons-m811e; [ ! -e $w/pids ] && exit 0
  for p in $(awk "{ print \$2 }" $w/pids); do kill -0 "$p" 2>/dev/null && exit 4; done; exit 0' ||
  { echo "an M8.11e run is already live on $host" >&2; exit 4; }
rsync -a "$stage/" "$host:inkcommons-m811e/"
ssh -o BatchMode=yes "$host" "cd ~/inkcommons-m811e && rm -f done pids &&
  (OTHER_PIDS=${OTHER_PIDS:-} setsid ./watch.sh > /dev/null 2>&1 < /dev/null &) &&
  cd repo && (setsid scripts/m811e/run.sh > ../run.log 2>&1 < /dev/null &) && sleep 5 && cat ../pids"
