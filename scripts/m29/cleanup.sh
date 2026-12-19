#!/usr/bin/env bash
# M2.9: stop anything left and delete ~/inkcommons-m29 on GEEKR9, only
# after fetch.sh verified the outputs.
# Usage: scripts/m29/cleanup.sh HOST LOCAL_OUT
set -euo pipefail
[ $# = 2 ] || { sed -n 2,4p "$0" >&2; exit 2; }
host=$1 out=$2
[ -s "$out/verified" ] && (cd "$out" && sha256sum --quiet -c outputs.sha256) ||
  { echo "outputs not verified locally: run fetch.sh first" >&2; exit 1; }
ssh "$host" 'set -eu; d=$HOME/inkcommons-m29; test -d "$d"
  touch "$d/done"
  for g in $(awk '\''$1 == "pgid" { print $2 }'\'' "$d/pids" 2>/dev/null); do kill -CONT -- "-$g" 2>/dev/null || true; kill -TERM -- "-$g" 2>/dev/null || true; done
  for p in $(awk '\''$1 == "watch" { print $2 }'\'' "$d/pids" 2>/dev/null); do kill "$p" 2>/dev/null || true; done
  chmod -R u+w "$d"; rm -rf "$d"; test ! -e "$d" && echo "removed $d"'
