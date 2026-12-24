#!/usr/bin/env bash
# M2.11: run one step of scripts/m211/run.sh on the training host under the
# limits of [compute] in eval/thresholds/m2.11-plucoll.toml.
#
#   cd WORK/repo && setsid nohup scripts/m211/launch.sh STEP [ARGS...] > ../launch.log 2>&1 < /dev/null &
#
# WORK is the directory staged by scripts/m211/stage.sh, at any path. Every
# process of the step (and the watcher) runs on the CPUs of M211_CPUS
# (default 0-3, taskset -c) at nice 19. The memory cap is a cgroup by
# default: the step runs in a transient user scope with MemoryMax=6G and
# MemorySwapMax=0, inside the user slice M211_SLICE when the host's owner
# assigns one (the slice's own cap then also applies), and run.sh checks
# both limits from inside before it starts. If the host has no user
# cgroup with the memory controller, set M211_CAP=ulimit: every process then
# gets `ulimit -v` 6 GiB and the watcher stops the step (SIGTERM to its
# process group) as soon as the group's resident memory exceeds 6 GiB or any
# of it is swapped out. Either way the watcher pauses the step (SIGSTOP)
# while MemAvailable is below 6 GiB and resumes it above 8 GiB.
# Logs and outputs: WORK/out (scripts/m211/run.sh), WORK/logs/watch.*.
set -euo pipefail
[ $# -ge 1 ] || { sed -n 2,17p "$0" >&2; exit 2; }
cd "$(dirname "$0")/../.."
top=$(cd .. && pwd)
[ -f "$top/inputs.sha256" ] && [ -f "$top/COMMIT" ] || { echo "run from WORK/repo of a directory staged by scripts/m211/stage.sh" >&2; exit 1; }
case "$top" in *inkcommons-private*|*/captures*) echo "private path refused: $top" >&2; exit 1 ;; *[[:space:]]*) echo "WORK must not contain spaces" >&2; exit 1 ;; esac
step=$1
shift
cap=${M211_CAP:-cgroup}
cpus=${M211_CPUS:-0-3}
[[ $cpus =~ ^[0-9]+(-[0-9]+)?(,[0-9]+(-[0-9]+)?)*$ ]] || { echo "M211_CPUS is a CPU list such as 0-3" >&2; exit 2; }
export M211_CPUS=$cpus
limits=(taskset -c "$cpus" nice -n 19)
slice=()
[ -n "${M211_SLICE:-}" ] && slice=(--slice="$M211_SLICE")
case "$cap" in
  cgroup)
    systemd-run --user "${slice[@]}" --scope --quiet -p MemoryMax=6G -p MemorySwapMax=0 true ||
      { echo "no user scope with MemoryMax: set M211_CAP=ulimit to use the per-process limit and the watcher's group cap" >&2; exit 1; }
    wrap=(systemd-run --user "${slice[@]}" --scope --quiet --collect --unit="m211-$step-$$" -p MemoryMax=6G -p MemorySwapMax=0 --) ;;
  ulimit)
    wrap=()
    ulimit -v $((6 * 1024 * 1024)) ;;
  *) echo "M211_CAP is cgroup or ulimit" >&2; exit 2 ;;
esac
mkdir -p "$top/logs" "$top/out"
rm -f "$top/done"
: > "$top/pids"
"${limits[@]}" scripts/m211/watch.sh "$top" "$cap" >> "$top/logs/watch.out" 2>&1 &
watcher=$!
status=0
trap 'touch "$top/done"; wait "$watcher" 2>/dev/null || true' EXIT
echo "$(date -u) launch $step $* (cap $cap)" >> "$top/logs/launch.log"
# setsid: the step gets its own process group, the only one the watcher signals.
"${limits[@]}" "${wrap[@]}" setsid --wait bash -c 'source scripts/m211/env.sh && exec scripts/m211/run.sh "$@"' _ \
  "$top/out" "$step" "$@" || status=$?
echo "$(date -u) $step finished with status $status" >> "$top/logs/launch.log"
exit "$status"
