#!/usr/bin/env bash
# M2.9 watcher, started next to run.sh in ~/inkcommons-m29 at nice 19.
# Every 10 s it logs MemAvailable, the memory pressure (PSI "full avg10" of
# /proc/pressure/memory), the 1-minute load and the number of Nix build
# processes (users nixbld*) to ./memory.log. It stops every process group
# listed in ./pids (SIGSTOP) while any of these holds:
#   - MemAvailable below 6 GiB             (reason "memory")
#   - PSI full avg10 at or above 1%        (reason "psi")
#   - a nixbld* process is running         (reason "nix": the host is a
#                                           Nix remote builder)
#   - the 1-minute load above 16           (reason "load")
# and resumes them (SIGCONT) only when none holds any more: MemAvailable
# above 6 GiB (above 8 GiB after a memory pause), PSI below 1%, no nixbld*
# process, and the load at or below 12 once a load pause began (the run's
# own nine processes stop counting while paused, so this avoids
# flapping). Every pause and resume goes to ./watch.log with its reasons.
# Ends when ./done exists, never leaving a group stopped. It signals only
# the run's own process group.
set -u
dir=$(cd "$(dirname "$0")" && pwd)
low=$((6 * 1024 * 1024)) high=$((8 * 1024 * 1024)) paused=0 reason=""
groups() { awk '$1 == "pgid" { print $2 }' "$dir/pids" 2>/dev/null; }
# PSI and load in hundredths, so 1% is 100 and a load of 16 is 1600.
psi() { awk '$1 == "full" { split($2, a, "="); printf "%d", a[2] * 100 + 0.5 }' /proc/pressure/memory; }
load() { awk '{ printf "%d", $1 * 100 + 0.5 }' /proc/loadavg; }
builds() { ps -eo user:32= | grep -c '^nixbld'; }
pct() { printf "%d.%02d" $(($1 / 100)) $(($1 % 100)); }
state() { echo "MemAvailable $kib KiB, PSI full avg10 $(pct "$full")%, load $(pct "$ld"), nixbld $nix"; }
# A fresh pids file: ids left from before a restart must never be signalled.
echo "watch $$" > "$dir/pids"
rm -f "$dir/done"
while [ ! -e "$dir/done" ]; do
  kib=$(awk '/MemAvailable/ { print $2 }' /proc/meminfo)
  full=$(psi) ld=$(load) nix=$(builds)
  echo "$(date +%s) $kib $full $ld $nix" >> "$dir/memory.log"
  if [ "$paused" = 0 ]; then
    why=""
    [ "$kib" -lt "$low" ] && why="memory"
    [ "$full" -ge 100 ] && why="${why:+$why+}psi"
    [ "$nix" -gt 0 ] && why="${why:+$why+}nix"
    [ "$ld" -gt 1600 ] && why="${why:+$why+}load"
    if [ -n "$why" ]; then
      for g in $(groups); do kill -STOP -- "-$g" 2>/dev/null; done
      paused=1 reason=$why
      echo "$(date -u) paused ($reason): $(state)" >> "$dir/watch.log"
    fi
  else
    # Reasons accumulate while paused, so every one must clear.
    [ "$kib" -lt "$low" ] && [[ $reason != *memory* ]] && reason="$reason+memory"
    [ "$full" -ge 100 ] && [[ $reason != *psi* ]] && reason="$reason+psi"
    [ "$nix" -gt 0 ] && [[ $reason != *nix* ]] && reason="$reason+nix"
    [ "$ld" -gt 1600 ] && [[ $reason != *load* ]] && reason="$reason+load"
    need=$low max_load=1600
    [[ $reason == *memory* ]] && need=$high
    [[ $reason == *load* ]] && max_load=1200
    if [ "$full" -lt 100 ] && [ "$kib" -gt "$need" ] && [ "$nix" = 0 ] && [ "$ld" -le "$max_load" ]; then
      for g in $(groups); do kill -CONT -- "-$g" 2>/dev/null; done
      paused=0
      echo "$(date -u) resumed after $reason: $(state)" >> "$dir/watch.log"
    fi
  fi
  sleep 10
done
for g in $(groups); do kill -CONT -- "-$g" 2>/dev/null; done
[ "$paused" = 1 ] && echo "$(date -u) resumed at exit" >> "$dir/watch.log"
exit 0
