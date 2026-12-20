#!/usr/bin/env bash
# M8.11f watcher, started next to run.sh in the work directory ~/latex-prior
# on the remote host (GEEKR9, which also hosts virtual machines). Every 10 s
# it logs MemAvailable, PSI memory `full avg10`, the running VMs (qemu
# processes), the thread mode of the job (./threads, written by run.sh) and
# the job's resident memory. Ceilings agreed with the host owner:
#   - full mode, 10 threads: only while no VM runs and MemAvailable >= 12 GiB;
#   - reduced mode, 4 threads and at most 6 GB of RAM otherwise.
# Actions:
#   - pause (kill -STOP the process group in ./run.pid) when MemAvailable
#     < 6 GiB, when the job's RSS exceeds 6 GiB in reduced mode, or while
#     ./HOLD exists; resume when MemAvailable > 8 GiB, the RSS is back under
#     the cap and there is no ./HOLD;
#   - in full mode, as soon as a VM runs or after 30 s with MemAvailable
#     < 12 GiB (not for a passing allocation peak), stop the current Julia
#     process (TERM): run.sh restarts it in reduced mode from its last
#     checkpoint;
#   - in reduced mode, after 15 min without a VM and with MemAvailable
#     >= 12 GiB, stop it the same way so that it restarts in full mode.
# With STRICT=1 (WULFENIX), the job is also paused while PSI memory
# `full avg10` >= 1 %, a nixbld process runs or the 1-minute load is above
# 16, and resumed when PSI is under 1 %, no nixbld process runs and the load
# is under 14.
# Every action is logged in ./watch.log. Ends when ./done exists, and never
# leaves the group stopped.
set -u
dir=$(cd "$(dirname "$0")" && pwd)
gib=$((1024 * 1024))
paused=0 clear=0 short=0
group() { awk '$1 == "pgid" { print $2 }' "$dir/run.pid" 2>/dev/null | tail -1; }
julia() { awk '$1 == "julia" { print $2 }' "$dir/run.pid" 2>/dev/null | tail -1; }
vms() { ps -eo comm= | grep -c -E '^qemu' || true; }
rss() { local p; p=$(julia); [ -n "$p" ] && awk '/VmRSS/ { print $2 }' "/proc/$p/status" 2>/dev/null || echo 0; }
full10() { awk '/^full/ { sub("avg10=", "", $2); print $2 }' /proc/pressure/memory 2>/dev/null || echo 0; }
echo "watch $$" >> "$dir/run.pid"
while [ ! -e "$dir/done" ]; do
  kib=$(awk '/MemAvailable/ { print $2 }' /proc/meminfo)
  vm=$(vms); r=$(rss); r=${r:-0}
  mode=$(cat "$dir/threads" 2>/dev/null || echo 0)
  hold=0; [ -e "$dir/HOLD" ] && hold=1
  echo "$(date +%s) $kib $(full10) vms=$vm mode=$mode rss=$r hold=$hold paused=$paused" >> "$dir/memory.log"
  g=$(group)
  over=0; [ "$mode" = 4 ] && [ "$r" -gt $((6 * gib)) ] && over=1
  busy=0 calm=1
  if [ "${STRICT:-0}" = 1 ]; then
    psi=$(full10); load=$(cut -d' ' -f1 /proc/loadavg); nix=$(ps -eo user= | grep -c '^nixbld' || true)
    awk -v p="$psi" -v l="$load" 'BEGIN { exit !(p >= 1 || l > 16) }' && busy=1
    [ "$nix" != 0 ] && busy=1
    awk -v p="$psi" -v l="$load" 'BEGIN { exit !(p < 1 && l < 14) }' || calm=0
    [ "$nix" != 0 ] && calm=0
  fi
  if [ -n "$g" ] && [ "$paused" = 0 ] && { [ "$kib" -lt $((6 * gib)) ] || [ "$over" = 1 ] || [ "$hold" = 1 ] || [ "$busy" = 1 ]; }; then
    kill -STOP -- "-$g" 2>/dev/null
    paused=1
    echo "$(date -u) paused: MemAvailable $kib KiB, RSS $r KiB, mode $mode, hold $hold, busy $busy" >> "$dir/watch.log"
  elif [ -n "$g" ] && [ "$paused" = 1 ] && [ "$kib" -gt $((8 * gib)) ] && [ "$over" = 0 ] && [ "$hold" = 0 ] && [ "$calm" = 1 ]; then
    kill -CONT -- "-$g" 2>/dev/null
    paused=0
    echo "$(date -u) resumed: MemAvailable $kib KiB" >> "$dir/watch.log"
  fi
  roomy=0; [ "$vm" = 0 ] && [ "$kib" -ge $((12 * gib)) ] && roomy=1
  if [ "$roomy" = 1 ]; then clear=$((clear + 10)); else clear=0; fi
  if [ "$kib" -lt $((12 * gib)) ]; then short=$((short + 10)); else short=0; fi
  p=$(julia)
  if [ -n "$p" ] && kill -0 "$p" 2>/dev/null && [ "$paused" = 0 ]; then
    if [ "$mode" = 10 ] && { [ "$vm" != 0 ] || [ "$short" -ge 30 ]; }; then
      kill -TERM "$p"
      echo "$(date -u) restart in reduced mode: VMs $vm, MemAvailable $kib KiB" >> "$dir/watch.log"
    elif [ "$mode" = 4 ] && [ "$clear" -ge 900 ]; then
      kill -TERM "$p"; clear=0
      echo "$(date -u) restart in full mode: no VM and MemAvailable $kib KiB for 15 min" >> "$dir/watch.log"
    fi
  fi
  sleep 10
done
g=$(group)
[ "$paused" = 1 ] && [ -n "$g" ] && kill -CONT -- "-$g" 2>/dev/null
exit 0
