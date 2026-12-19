#!/usr/bin/env bash
# M8.11e watcher, started next to run.sh in the work directory. Every 10 s it
# logs MemAvailable, PSI memory `full avg10`, the 1-minute load and the
# number of Nix build processes (users nixbld*). It stops every process
# group listed in ./pids (kill -STOP) when
#   - MemAvailable < 6 GiB, or
#   - full avg10 >= 1.00 %, or
#   - a Nix build runs (the host is a Nix remote builder), or
#   - the load is above LOAD_HIGH (default 16 on 24 threads), or
#   - a process listed in the file OTHER_PIDS (another
#     run) is alive (none by default; another run on the host is coordinated
#     by message, one at a time),
# and resumes them once MemAvailable > 8 GiB, full avg10 < 0.50 %, no Nix
# build has run for 60 s, the load is below LOAD_LOW (default 12) and no
# OTHER_PIDS process is alive. Every
# pause and resume is logged in ./watch.log. Ends when ./done exists, and
# never leaves a group stopped.
set -u
dir=$(cd "$(dirname "$0")" && pwd)
low=$((6 * 1024 * 1024)) high=$((8 * 1024 * 1024)) paused=0 quiet=0
LOAD_HIGH=${LOAD_HIGH:-16} LOAD_LOW=${LOAD_LOW:-12}
groups() { awk '$1 == "pgid" { print $2 }' "$dir/pids" 2>/dev/null; }
full10() { awk '/^full/ { sub("avg10=", "", $2); print $2 }' /proc/pressure/memory 2>/dev/null || echo 0; }
cents() { awk -v v="$1" 'BEGIN { printf "%d", v * 100 }'; }
builds() { ps -eo user= | grep -c '^nixbld' || true; }
OTHER_PIDS=${OTHER_PIDS:-}
others() { # live processes of another run on this host
  local n=0
  for p in $(awk '{ print $2 }' "$OTHER_PIDS" 2>/dev/null); do kill -0 "$p" 2>/dev/null && n=$((n + 1)); done
  echo "$n"
}
echo "watch $$" >> "$dir/pids"
while [ ! -e "$dir/done" ]; do
  kib=$(awk '/MemAvailable/ { print $2 }' /proc/meminfo)
  psi=$(full10); c=$(cents "$psi")
  load=$(cut -d' ' -f1 /proc/loadavg); l=$(cents "$load")
  nb=$(( $(builds) + $(others) ))
  if [ "$nb" -gt 0 ]; then quiet=0; else quiet=$((quiet + 10)); fi
  echo "$(date +%s) $kib $psi $load $nb" >> "$dir/memory.log"
  if [ "$paused" = 0 ] && { [ "$kib" -lt "$low" ] || [ "$c" -ge 100 ] || [ "$nb" -gt 0 ] || [ "$l" -gt $((LOAD_HIGH * 100)) ]; }; then
    for g in $(groups); do kill -STOP -- "-$g" 2>/dev/null; done
    paused=1
    echo "$(date -u) paused: MemAvailable $kib KiB, full avg10 $psi, load $load, nix builds or other runs $nb" >> "$dir/watch.log"
  elif [ "$paused" = 1 ] && [ "$kib" -gt "$high" ] && [ "$c" -lt 50 ] && [ "$quiet" -ge 60 ] && [ "$l" -lt $((LOAD_LOW * 100)) ]; then
    for g in $(groups); do kill -CONT -- "-$g" 2>/dev/null; done
    paused=0
    echo "$(date -u) resumed: MemAvailable $kib KiB, full avg10 $psi, load $load" >> "$dir/watch.log"
  fi
  sleep 10
done
for g in $(groups); do kill -CONT -- "-$g" 2>/dev/null; done
