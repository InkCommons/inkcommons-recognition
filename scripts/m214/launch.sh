#!/usr/bin/env bash
# M2.14: run one step of scripts/m214/run.sh on the training host under the
# limits of [compute] in eval/thresholds/m2.14-lines.toml.
#
#   cd WORK/repo && setsid nohup scripts/m214/launch.sh STEP [ARGS...] > ../launch.log 2>&1 < /dev/null &
#
# WORK is the directory staged by scripts/m214/stage.sh. Every process of the
# step and the watcher runs in a transient user scope inside the slice
# M214_SLICE (default inkcommons.slice), on the CPUs of M214_CPUS (default
# 8-15, taskset -c) at nice 19:
#   systemd-run --user --slice=SLICE --scope ... taskset -c CPUS nice -n 19 CMD
# The step's scope is capped at MemoryMax=M214_MEMORY (default 8G, at most 8G;
# [compute] of the rule) and MemorySwapMax=0 (the slice's own cap also
# applies), and run.sh checks the cap, CPUs and nice from inside before it
# starts. The watcher (scripts/m211/watch.sh) pauses
# the step (SIGSTOP) while MemAvailable is below 6 GiB and resumes it above
# 8 GiB. Logs and outputs: WORK/out (scripts/m214/run.sh), WORK/logs.
set -euo pipefail
[ $# -ge 1 ] || { sed -n 2,17p "$0" >&2; exit 2; }
cd "$(dirname "$0")/../.."
top=$(cd .. && pwd)
[ -f "$top/inputs.sha256" ] && [ -f "$top/COMMIT" ] && [ -f "$top/start.tsv" ] ||
  { echo "run from WORK/repo of a directory staged by scripts/m214/stage.sh" >&2; exit 1; }
case "$top" in *inkcommons-private*|*/captures*) echo "private path refused: $top" >&2; exit 1 ;; *[[:space:]]*) echo "WORK must not contain spaces" >&2; exit 1 ;; esac
step=$1
shift
cpus=${M214_CPUS:-8-15}
slice=${M214_SLICE:-inkcommons.slice}
[[ $cpus =~ ^[0-9]+(-[0-9]+)?(,[0-9]+(-[0-9]+)?)*$ ]] || { echo "M214_CPUS is a CPU list such as 8-15" >&2; exit 2; }
[[ $slice =~ ^[A-Za-z0-9_.-]+\.slice$ ]] || { echo "M214_SLICE is a slice name such as inkcommons.slice" >&2; exit 2; }
memory=${M214_MEMORY:-8G}
[[ $memory =~ ^[0-9]+G$ ]] && awk -v m="${memory%G}" 'BEGIN { exit !(m > 0 && m <= 8) }' ||
  { echo "M214_MEMORY is 1G to 8G, such as 8G" >&2; exit 2; }
export M214_CPUS=$cpus M214_MEMORY=$memory
limits=(taskset -c "$cpus" nice -n 19)
scope() { # UNIT [PROPERTIES...] -- CMD...
  local unit=$1
  shift
  systemd-run --user --slice="$slice" --scope --quiet --collect --unit="$unit" "$@"
}
systemd-run --user --slice="$slice" --scope --quiet -p MemoryMax="$memory" -p MemorySwapMax=0 true ||
  { echo "no user scope with MemoryMax in $slice" >&2; exit 1; }
mkdir -p "$top/logs" "$top/out"
rm -f "$top/done"
: > "$top/pids"
scope "m214-watch-$$" -- "${limits[@]}" bash scripts/m211/watch.sh "$top" cgroup >> "$top/logs/watch.out" 2>&1 &
watcher=$!
status=0
trap 'touch "$top/done"; wait "$watcher" 2>/dev/null || true' EXIT
echo "$(date -u) launch $step $* (slice $slice, cpus $cpus, memory $memory)" >> "$top/logs/launch.log"
# setsid: the step gets its own process group, the only one the watcher signals.
scope "m214-$step-$$" -p MemoryMax="$memory" -p MemorySwapMax=0 -- "${limits[@]}" \
  setsid --wait bash -c 'source scripts/m211/env.sh && exec scripts/m214/run.sh "$@"' _ "$top/out" "$step" "$@" ||
  status=$?
echo "$(date -u) $step finished with status $status" >> "$top/logs/launch.log"
exit "$status"
