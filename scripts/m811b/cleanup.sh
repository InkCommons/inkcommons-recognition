#!/usr/bin/env bash
# M8.11b: after every model is fetched and checked, stop anything left and
# delete the remote work directory. Usage: scripts/m811b/cleanup.sh HOST
set -euo pipefail
host=$1
ssh -o BatchMode=yes "$host" 'cd inkcommons-m811b 2>/dev/null || exit 0
  for g in $(awk "\$1 == \"pgid\" {print \$2}" pids 2>/dev/null); do kill -CONT -- -$g 2>/dev/null; kill -TERM -- -$g 2>/dev/null; done
  touch done; sleep 15; cd ~ && chmod -R u+w inkcommons-m811b && rm -rf inkcommons-m811b && echo removed'
