#!/usr/bin/env bash
# M2.8 memory watcher, started next to run.sh in ~/inkcommons-m28: log
# MemAvailable every 10 s; below 6 GiB stop every process group listed in
# ./pids (kill -STOP), resume above 8 GiB. Ends when ./done exists.
set -u
dir=$(cd "$(dirname "$0")" && pwd)
low=$((6 * 1024 * 1024)) high=$((8 * 1024 * 1024)) paused=0
groups() { awk '$1 == "pgid" { print $2 }' "$dir/pids" 2>/dev/null; }
echo "watch $$" >> "$dir/pids"
while [ ! -e "$dir/done" ]; do
  kib=$(awk '/MemAvailable/ { print $2 }' /proc/meminfo)
  echo "$(date +%s) $kib" >> "$dir/memory-kib.log"
  if [ "$paused" = 0 ] && [ "$kib" -lt "$low" ]; then
    for g in $(groups); do kill -STOP -- "-$g" 2>/dev/null; done
    paused=1; echo "$(date -u) paused at $kib KiB" >> "$dir/watch.log"
  elif [ "$paused" = 1 ] && [ "$kib" -gt "$high" ]; then
    for g in $(groups); do kill -CONT -- "-$g" 2>/dev/null; done
    paused=0; echo "$(date -u) resumed at $kib KiB" >> "$dir/watch.log"
  fi
  sleep 10
done
# Never leave a group stopped.
for g in $(groups); do kill -CONT -- "-$g" 2>/dev/null; done
