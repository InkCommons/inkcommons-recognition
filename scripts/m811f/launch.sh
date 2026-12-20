#!/usr/bin/env bash
# M8.11f: copy the stage to HOST (GEEKR9) and start the watcher and the run,
# unless an M8.11f run is already live there (exit 4). Also used to restart:
# what ~/latex-prior already holds (base model, checkpoints, samples) is
# kept. Julia comes from a Nix shell (nixpkgs#julia-bin).
# VARIANTS (default "permissive bysa"), STRICT (1 for WULFENIX, see
# watch.sh) and CPUS (see run.sh) are passed on to the host. JULIA_FROM=path
# uses the host's own Julia instead of the Nix shell.
# Usage: scripts/m811f/launch.sh HOST STAGE
set -euo pipefail
[ $# = 2 ] || { sed -n 2,6p "$0" >&2; exit 2; }
host=$1 stage=$2
[ -e "$stage/inputs.sha256" ] || { echo "no stage in $stage" >&2; exit 2; }
ssh -o BatchMode=yes "$host" 'w=~/latex-prior; [ ! -e $w/run.pid ] && exit 0
  for p in $(awk "\$1 != \"pgid\" { print \$2 }" $w/run.pid); do kill -0 "$p" 2>/dev/null && exit 4; done; exit 0' ||
  { echo "an M8.11f run is already live on $host" >&2; exit 4; }
rsync -a "$stage/" "$host:latex-prior/"
env="VARIANTS='${VARIANTS:-permissive bysa}' STRICT=${STRICT:-0} CPUS=${CPUS:-} JULIA_FROM=${JULIA_FROM:-nix}"
ssh -o BatchMode=yes "$host" "export $env; "'cd ~/latex-prior && rm -f run.pid done threads && chmod +x watch.sh repo/scripts/m811f/*.sh &&
  setsid nohup ./watch.sh > /dev/null 2>&1 < /dev/null &
  sleep 1
  cd ~/latex-prior/repo
  if [ "$JULIA_FROM" = path ]; then
    setsid nohup scripts/m811f/run.sh > ../run.out 2>&1 < /dev/null &
  else
    NIX_CONFIG="experimental-features = nix-command flakes" setsid nohup \
      nix shell nixpkgs#julia-bin -c scripts/m811f/run.sh > ../run.out 2>&1 < /dev/null &
  fi
  sleep 20; cat ~/latex-prior/run.pid; cat ~/latex-prior/progress.log 2>/dev/null'
