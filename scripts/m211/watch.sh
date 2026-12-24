#!/usr/bin/env bash
# M2.11 watcher, started by launch.sh. Usage: watch.sh WORK cgroup|ulimit
# Every 10 s it logs MemAvailable, PSI memory "full avg10", the 1-minute load
# and the resident and swapped memory of the step's process group (pgid in
# WORK/pids, written by run.sh) to WORK/logs/memory.log. It pauses the group
# (SIGSTOP) while MemAvailable is below 6 GiB and resumes it (SIGCONT) above
# 8 GiB. With the ulimit cap it also enforces the group cap: SIGTERM to the
# group when its resident memory exceeds 6 GiB or any of it is swapped out
# (logged as "cap"). Every pause, resume and stop goes to WORK/logs/watch.log.
# Ends when WORK/done exists, never leaving the group stopped. It signals only
# the step's own process group.
set -u
top=$1 cap=$2
low=$((6 * 1024 * 1024)) high=$((8 * 1024 * 1024)) limit=$((6 * 1024 * 1024)) paused=0
log=$top/logs
group() { awk '$1 == "pgid" { g = $2 } END { print g }' "$top/pids" 2>/dev/null; }
# Resident and swapped KiB of every process in group $1.
usage() {
  local g=$1 rss=0 swap=0 p stat r s
  for p in /proc/[0-9]*; do
    stat=$(cat "$p/stat" 2>/dev/null) || continue
    stat=${stat##*) }
    set -- $stat
    [ "${3:-}" = "$g" ] || continue
    r=$(awk '/^VmRSS:/ { print $2 }' "$p/status" 2>/dev/null)
    s=$(awk '/^VmSwap:/ { print $2 }' "$p/status" 2>/dev/null)
    rss=$((rss + ${r:-0})) swap=$((swap + ${s:-0}))
  done
  echo "$rss $swap"
}
psi() { awk '$1 == "full" { split($2, a, "="); print a[2] }' /proc/pressure/memory 2>/dev/null; }
peak=0
while [ ! -e "$top/done" ]; do
  kib=$(awk '/MemAvailable/ { print $2 }' /proc/meminfo)
  g=$(group)
  read -r rss swap < <( [ -n "$g" ] && usage "$g" || echo "0 0")
  (( rss > peak )) && peak=$rss
  echo "$(date +%s) $kib $(psi) $(cut -d' ' -f1 /proc/loadavg) ${g:-0} $rss $swap" >> "$log/memory.log"
  if [ -n "$g" ]; then
    if [ "$cap" = ulimit ] && { (( rss > limit )) || (( swap > 0 )); }; then
      kill -CONT -- "-$g" 2>/dev/null; kill -TERM -- "-$g" 2>/dev/null
      echo "$(date -u) cap: stopped group $g at $rss KiB resident, $swap KiB swapped" >> "$log/watch.log"
      paused=0
    elif [ "$paused" = 0 ] && (( kib < low )); then
      kill -STOP -- "-$g" 2>/dev/null
      paused=1
      echo "$(date -u) paused: MemAvailable $kib KiB" >> "$log/watch.log"
    elif [ "$paused" = 1 ] && (( kib > high )); then
      kill -CONT -- "-$g" 2>/dev/null
      paused=0
      echo "$(date -u) resumed: MemAvailable $kib KiB" >> "$log/watch.log"
    fi
  fi
  sleep 10
done
g=$(group)
[ -n "$g" ] && kill -CONT -- "-$g" 2>/dev/null
echo "$(date -u) watcher done, peak group resident memory $peak KiB" >> "$log/watch.log"
exit 0
