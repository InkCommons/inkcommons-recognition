#!/usr/bin/env bash
# M2.9 memory watcher, started next to run.sh in ~/inkcommons-m29. Every
# 10 s it logs MemAvailable and the memory pressure (PSI "full avg10" of
# /proc/pressure/memory) to ./memory.log. It stops every process group
# listed in ./pids (SIGSTOP) when MemAvailable falls below 6 GiB or PSI full
# avg10 reaches 1%, and resumes them (SIGCONT) only when PSI is below 1% and
# MemAvailable is above 6 GiB (above 8 GiB after a memory pause). Every
# pause and resume goes to ./watch.log with its reason. Ends when ./done
# exists, never leaving a group stopped.
set -u
dir=$(cd "$(dirname "$0")" && pwd)
low=$((6 * 1024 * 1024)) high=$((8 * 1024 * 1024)) paused=0 reason=""
groups() { awk '$1 == "pgid" { print $2 }' "$dir/pids" 2>/dev/null; }
# PSI in hundredths of a percent, so 1% is 100 (integers only in bash).
psi() { awk '$1 == "full" { split($2, a, "="); printf "%d", a[2] * 100 }' /proc/pressure/memory; }
pct() { printf "%d.%02d%%" $(($1 / 100)) $(($1 % 100)); }
echo "watch $$" >> "$dir/pids"
while [ ! -e "$dir/done" ]; do
  kib=$(awk '/MemAvailable/ { print $2 }' /proc/meminfo)
  full=$(psi)
  echo "$(date +%s) $kib $full" >> "$dir/memory.log"
  if [ "$paused" = 0 ] && { [ "$kib" -lt "$low" ] || [ "$full" -ge 100 ]; }; then
    reason=""
    [ "$kib" -lt "$low" ] && reason="memory"
    [ "$full" -ge 100 ] && reason="${reason:+$reason+}psi"
    for g in $(groups); do kill -STOP -- "-$g" 2>/dev/null; done
    paused=1
    echo "$(date -u) paused ($reason): MemAvailable $kib KiB, PSI full avg10 $(pct "$full")" >> "$dir/watch.log"
  elif [ "$paused" = 1 ]; then
    need=$low
    [[ $reason == *memory* ]] && need=$high
    if [ "$full" -lt 100 ] && [ "$kib" -gt "$need" ]; then
      for g in $(groups); do kill -CONT -- "-$g" 2>/dev/null; done
      paused=0
      echo "$(date -u) resumed after $reason: MemAvailable $kib KiB, PSI full avg10 $(pct "$full")" >> "$dir/watch.log"
    fi
  fi
  sleep 10
done
for g in $(groups); do kill -CONT -- "-$g" 2>/dev/null; done
[ "$paused" = 1 ] && echo "$(date -u) resumed at exit" >> "$dir/watch.log"
exit 0
