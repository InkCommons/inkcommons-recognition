#!/usr/bin/env bash
# M2.9: stop anything left and delete ~/inkcommons-m29 on WULFENIX, only
# after fetch.sh verified the outputs, then confirm that no process of the
# run is left.
# Usage: scripts/m29/cleanup.sh HOST LOCAL_OUT
# Signals only processes whose working directory is inside
# ~/inkcommons-m29 (the run, its julia and inkrec workers, the watcher):
# never a process group id from an old pids file, never the Converix node
# agent or a VM.
set -euo pipefail
[ $# = 2 ] || { sed -n 2,9p "$0" >&2; exit 2; }
host=$1 out=$2
[ -s "$out/verified" ] && (cd "$out" && sha256sum --quiet -c outputs.sha256) ||
  { echo "outputs not verified locally: run fetch.sh first" >&2; exit 1; }
ssh -o BatchMode=yes "$host" 'bash -s' <<'EOF'
set -eu
d=$HOME/inkcommons-m29
test -d "$d"
touch "$d/done"
ours() {
  for p in /proc/[0-9]*; do
    c=$(readlink "$p/cwd" 2>/dev/null) || continue
    case "$c" in "$d"|"$d"/*) echo "${p#/proc/}" ;; esac
  done
}
for p in $(ours); do kill -CONT "$p" 2>/dev/null || true; kill -TERM "$p" 2>/dev/null || true; done
for _ in 1 2 3 4 5 6; do [ -z "$(ours)" ] && break; sleep 5; done
for p in $(ours); do kill -KILL "$p" 2>/dev/null || true; done
sleep 1
left=$(ours)
chmod -R u+w "$d"
rm -rf "$d"
test ! -e "$d"
echo "removed $d"
if [ -n "$left" ]; then echo "processes left: $left"; exit 1; fi
echo "no process left: $(pgrep -u "$USER" -f 'inkcommons-m29|m29\.jl|inkrec|watch\.sh' | wc -l) matching inkcommons-m29, m29.jl, inkrec or watch.sh"
df -h / | tail -1
EOF
