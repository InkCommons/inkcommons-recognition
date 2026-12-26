#!/usr/bin/env bash
# M2.14: on the training host, after the local copy of WORK/out was checked
# (`sha256sum -c outputs.sha256` in the copy), stop anything left of the
# run, delete WORK and confirm that no process is left.
#
#   scripts/m214/cleanup.sh WORK DIGEST
#
# DIGEST is the SHA-256 of the checked copy's outputs.sha256: it must equal
# that of WORK/out/outputs.sha256, so nothing is deleted before its copy is
# checked.
# Run it from outside WORK: `cd && bash WORK/repo/scripts/m214/cleanup.sh WORK
# DIGEST` (bash keeps reading the deleted script). Signals only
# processes whose working directory is inside WORK and the run's transient
# user scopes (m214-*), never anything else.
set -euo pipefail
[ $# = 2 ] || { sed -n 2,15p "$0" >&2; exit 2; }
work=$(cd "$1" && pwd) digest=$2
[ -f "$work/inputs.sha256" ] && [ -f "$work/COMMIT" ] && [ -f "$work/start.tsv" ] || { echo "$work is not a staged M2.14 work directory" >&2; exit 1; }
case "$PWD/" in "$work"/*) echo "run from outside $work" >&2; exit 1 ;; esac
[ "$(sha256sum "$work/out/outputs.sha256" | cut -d' ' -f1)" = "$digest" ] ||
  { echo "digest differs from WORK/out/outputs.sha256: copy the outputs and check them again" >&2; exit 1; }
touch "$work/done"
ours() {
  for p in /proc/[0-9]*; do
    c=$(readlink "$p/cwd" 2>/dev/null) || continue
    case "$c" in "$work"|"$work"/*) echo "${p#/proc/}" ;; esac
  done
}
for p in $(ours); do kill -CONT "$p" 2>/dev/null || true; kill -TERM "$p" 2>/dev/null || true; done
for _ in 1 2 3 4 5 6; do [ -z "$(ours)" ] && break; sleep 5; done
for p in $(ours); do kill -KILL "$p" 2>/dev/null || true; done
sleep 1
for u in $(systemctl --user list-units --plain --no-legend 'm214-*' 2>/dev/null | awk '{ print $1 }'); do
  systemctl --user stop "$u" || true
done
left=$(ours)
chmod -R u+w "$work"
rm -rf "$work"
test ! -e "$work"
echo "removed $work"
[ -z "$left" ] || { echo "processes left: $left" >&2; exit 1; }
scopes=$(systemctl --user list-units --plain --no-legend 'm214-*' 2>/dev/null | wc -l)
[ "$scopes" = 0 ] || { echo "$scopes m214 scopes left" >&2; exit 1; }
echo "no process left in $work, no m214 scope left"
df -h "$(dirname "$work")" | tail -1
