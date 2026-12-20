#!/usr/bin/env bash
# M8.12: after every model is fetched and checked, stop anything left,
# delete the remote work directory, then verify the deletion: the home
# directory listing must show no inkcommons-m812 entry, and no file under
# the home directory (depth 4, outside other runs) may hold the real
# feature set's name or any PATTERN given (for example the capture id,
# passed on the command line, never written in the repository). Prints the
# listing and the counts. Usage: scripts/m812/cleanup.sh HOST [PATTERN...]
set -euo pipefail
host=$1; shift
ssh -o BatchMode=yes "$host" 'cd inkcommons-m812 2>/dev/null || exit 0
  for g in $(awk "\$1 == \"pgid\" {print \$2}" pids 2>/dev/null); do kill -CONT -- -$g 2>/dev/null; kill -TERM -- -$g 2>/dev/null; done
  touch done; sleep 15; cd ~ && chmod -R u+w inkcommons-m812 && rm -rf inkcommons-m812 && echo removed'
patterns=(m8.12-real-augmented "$@")
args=$(printf -- "-e %q " "${patterns[@]}")
ssh -o BatchMode=yes "$host" "echo '--- home listing'; ls -la ~
  test -e ~/inkcommons-m812 && { echo 'work directory still present'; exit 1; }
  n=\$(find ~ -maxdepth 4 -name '*m812*' 2>/dev/null | wc -l); echo \"entries named m812: \$n\"
  h=\$(grep -rIl --exclude-dir=.julia --exclude-dir=.cache $args ~ 2>/dev/null | wc -l); echo \"files holding a pattern: \$h\"
  [ \"\$n\" = 0 ] && [ \"\$h\" = 0 ] && echo 'deletion verified'"
