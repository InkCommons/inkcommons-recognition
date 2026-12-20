#!/usr/bin/env bash
# M8.11f: after the outputs are fetched and checked, stop anything left,
# delete ~/latex-prior on HOST (base model, fine-tuned weights, corpora,
# Julia depot) and verify the deletion. Usage: scripts/m811f/cleanup.sh HOST
set -euo pipefail
host=$1
ssh -o BatchMode=yes "$host" 'cd ~/latex-prior 2>/dev/null || exit 0
  g=$(awk "\$1 == \"pgid\" {print \$2}" run.pid 2>/dev/null | tail -1)
  [ -n "$g" ] && { kill -CONT -- -$g 2>/dev/null; kill -TERM -- -$g 2>/dev/null; }
  touch done; sleep 15; cd ~ && chmod -R u+w latex-prior && rm -rf latex-prior && echo removed'
ssh -o BatchMode=yes "$host" 'test -e ~/latex-prior && { echo "work directory still present"; exit 1; }
  n=$(find ~ -maxdepth 3 -name "latex-prior*" 2>/dev/null | wc -l); echo "entries named latex-prior: $n"
  [ "$n" = 0 ] && echo "deletion verified"'
