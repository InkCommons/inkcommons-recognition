#!/usr/bin/env bash
# M2.10: after every model is fetched and checked, stop anything left,
# delete the remote work directory (with the staged writer ink), then
# verify the deletion: no inkcommons-m210 entry in the home directory, no
# file under it (depth 4, outside other runs and the Julia depot) named
# like a writer sample (c01-word-0001.inkml…), and no file holding any
# PATTERN given (for example a capture id, passed on the command line,
# never written in the repository). Prints the listing and the counts.
# Usage: scripts/m210/cleanup.sh HOST [PATTERN...]
set -euo pipefail
host=$1; shift
ssh -o BatchMode=yes "$host" 'cd inkcommons-m210 2>/dev/null || exit 0
  for g in $(awk "\$1 == \"pgid\" {print \$2}" pids 2>/dev/null); do kill -CONT -- -$g 2>/dev/null; kill -TERM -- -$g 2>/dev/null; done
  touch done; sleep 15; cd ~ && chmod -R u+w inkcommons-m210 && rm -rf inkcommons-m210 && echo removed'
args=""
[ $# -gt 0 ] && args=$(printf -- "-e %q " "$@")
ssh -o BatchMode=yes "$host" "echo '--- home listing'; ls -la ~
  test -e ~/inkcommons-m210 && { echo 'work directory still present'; exit 1; }
  n=\$(find ~ -maxdepth 4 \( -name '*m210*' -o -name 'c[0-9][0-9]-word-*' \) 2>/dev/null | wc -l); echo \"entries named m210 or like a writer sample: \$n\"
  h=0; [ -n \"$args\" ] && h=\$(grep -rIl --exclude-dir=.julia --exclude-dir=.cache $args ~ 2>/dev/null | wc -l); echo \"files holding a pattern: \$h\"
  [ \"\$n\" = 0 ] && [ \"\$h\" = 0 ] && echo 'deletion verified'"
