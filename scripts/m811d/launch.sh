#!/usr/bin/env bash
# M8.11d: copy the stage to HOST and start the watcher and the run, only if
# the M2.9 run on that host has finished: its directory is gone, or no
# process listed in ~/inkcommons-m29/pids is alive. Exits 3 otherwise, so a
# caller can wait and retry. Also used to restart: what the remote work
# directory already holds (models, corpora, features) is kept.
# Usage: scripts/m811d/launch.sh HOST STAGE
set -euo pipefail
[ $# = 2 ] || { sed -n 2,7p "$0" >&2; exit 2; }
host=$1 stage=$2
[ -e "$stage/inputs.sha256" ] || { echo "no stage in $stage" >&2; exit 2; }
ssh -o BatchMode=yes "$host" 'f=~/inkcommons-m29/pids; [ -e "$f" ] || exit 0
  for p in $(awk "{ print \$2 }" "$f"); do kill -0 "$p" 2>/dev/null && exit 3; done; exit 0' ||
  { echo "M2.9 still has a live process on $host: not starting" >&2; exit 3; }
ssh -o BatchMode=yes "$host" 'w=~/inkcommons-m811d; [ ! -e $w/pids ] && exit 0
  for p in $(awk "{ print \$2 }" $w/pids); do kill -0 "$p" 2>/dev/null && exit 4; done; exit 0' ||
  { echo "an M8.11d run is already live on $host" >&2; exit 4; }
rsync -a "$stage/" "$host:inkcommons-m811d/"
ssh -o BatchMode=yes "$host" 'cd ~/inkcommons-m811d && rm -f done pids &&
  (setsid ./watch.sh > /dev/null 2>&1 < /dev/null &) &&
  cd repo && (setsid scripts/m811d/run.sh > ../run.log 2>&1 < /dev/null &) && sleep 5 && cat ../pids'
