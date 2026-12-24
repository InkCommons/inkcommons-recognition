#!/usr/bin/env bash
# M2.11: check a local copy of the training host's WORK/out before anything
# reads it, and print the digest that cleanup.sh needs on the host.
#
#   scripts/m211/verify.sh LOCAL_OUT
#
# LOCAL_OUT is a copy of WORK/out (rsync -a HOST:WORK/out/ LOCAL_OUT/). Checks
# every file against outputs.sha256, that every file is listed, that no ink
# came back, and that every listed checkpoint has a run.json naming the
# rule. Writes LOCAL_OUT/verified with the SHA-256 of outputs.sha256.
set -euo pipefail
[ $# = 1 ] || { sed -n 2,10p "$0" >&2; exit 2; }
out=$(cd "$1" && pwd)
case "$out" in *inkcommons-private*|*/captures*) echo "private path refused: $out" >&2; exit 1 ;; esac
cd "$out"
[ -s outputs.sha256 ] || { echo "no outputs.sha256: the step did not finish" >&2; exit 1; }
sha256sum --quiet -c outputs.sha256
unlisted=$(comm -13 <(sed 's/^[0-9a-f]*  //' outputs.sha256 | sort) \
  <(find . -type f ! -name outputs.sha256 ! -name verified | sort) | head -1)
[ -z "$unlisted" ] || { echo "file not in outputs.sha256: $unlisted" >&2; exit 1; }
[ -z "$(find . -name '*.inkml' -print -quit)" ] || { echo "ink in the outputs" >&2; exit 1; }
for m in $(find runs -name model.safetensors 2>/dev/null | sort); do
  grep -q 'm2.11-plucoll.toml\|rule_sha256' "$(dirname "$m")/run.json" || { echo "no run manifest for $m" >&2; exit 1; }
done
digest=$(sha256sum outputs.sha256 | cut -d' ' -f1)
echo "$digest" > verified
echo "verified $(wc -l < outputs.sha256) files; cleanup digest $digest"
