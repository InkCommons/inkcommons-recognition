#!/usr/bin/env bash
# M2.9: follow the WULFENIX run from the local machine and copy each seed
# back as soon as its three arms are trained, since the host may be
# switched off at any time. Read-only on the host, apart from rsync reads.
# Usage: scripts/m29/follow.sh HOST LOCAL_OUT [SECONDS]
#   HOST       ssh name of WULFENIX
#   LOCAL_OUT  local directory (for example models/m29), created if needed
#   SECONDS    poll interval (default 120)
# Prints one line per event: seed copied and verified, host unreachable or
# back, run ended. Exits when ~/inkcommons-m29/done exists on the host;
# fetch.sh then copies and verifies everything.
set -uo pipefail
[ $# -ge 2 ] || { sed -n 2,11p "$0" >&2; exit 2; }
host=$1 out=$2 every=${3:-120}
mkdir -p "$out/remote"
ssh_() { ssh -o BatchMode=yes -o ConnectTimeout=15 "$host" "$@"; }
reachable=1
while true; do
  if ! listing=$(ssh_ 'cd ~/inkcommons-m29 2>/dev/null && ls repo/models/m29/status 2>/dev/null; test -e done && echo DONE; true'); then
    [ "$reachable" = 1 ] && echo "$(date -u) $host unreachable"
    reachable=0
    sleep "$every"
    continue
  fi
  [ "$reachable" = 0 ] && echo "$(date -u) $host back"
  reachable=1
  for f in progress.log watch.log memory.log; do
    rsync -a "$host:inkcommons-m29/$f" "$out/remote/" 2>/dev/null
  done
  for seed in 7 17 27; do
    grep -qx "$seed" <<< "$listing" || continue
    [ -e "$out/status/$seed.fetched" ] && continue
    mkdir -p "$out/$seed" "$out/status" "$out/logs"
    rsync -a "$host:inkcommons-m29/repo/models/m29/$seed/" "$out/$seed/" &&
      rsync -a "$host:inkcommons-m29/repo/models/m29/status/" "$out/status/" &&
      rsync -a "$host:inkcommons-m29/repo/models/m29/logs/" "$out/logs/" || continue
    ok=1
    for arm in control delayed start; do
      sed "s| models/m29/| $out/|" "$out/status/$seed-$arm" | sha256sum --quiet -c || ok=0
    done
    if [ "$ok" = 1 ]; then
      touch "$out/status/$seed.fetched"
      echo "$(date -u) seed $seed copied and verified"
    else
      echo "$(date -u) seed $seed copied but a checkpoint hash differs"
    fi
  done
  if grep -qx DONE <<< "$listing"; then
    echo "$(date -u) run ended: $(ssh_ 'tail -n 3 ~/inkcommons-m29/progress.log' | tr '\n' ' ')"
    exit 0
  fi
  sleep "$every"
done
