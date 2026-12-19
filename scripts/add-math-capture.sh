#!/usr/bin/env bash
# Add one maths capture ZIP to inkcommons-volunteer-math and rebuild the
# corpus. The ZIP's prompt list decides its split: lists 1 and 3 are test,
# list 2 dev (valid), the Evaluate page's list (math-eval-v1) eval-extra,
# never used for selection or testing. See docs/data/math-capture.md.
# Usage: scripts/add-math-capture.sh path/to/inkcommons-math-capture-set2-dev.zip
set -euo pipefail
zip=$(realpath "${1:?usage: scripts/add-math-capture.sh ZIP}")
cd "$(dirname "$0")/.."
raw=data/raw/inkcommons-volunteer-math
out=data/generated/inkcommons-volunteer-math
mkdir -p "$raw" data/generated
sum=$(sha256sum "$zip" | cut -d' ' -f1)
present=0
for f in "$raw"/*.zip; do
  [ -e "$f" ] && [ "$(sha256sum "$f" | cut -d' ' -f1)" = "$sum" ] && present=1
done
if [ "$present" = 1 ]; then
  echo "already in $raw"
else
  cp "$zip" "$raw/${sum:0:16}.zip"
fi
tmp=$(mktemp -u data/generated/.inkcommons-volunteer-math.XXXXXXXX)
cargo run --quiet --locked --release -p inkcommons-corpora -- convert --format math-capture \
  --dataset inkcommons-volunteer-math --input "$raw" --out "$tmp"
rm -rf "$out"
mv "$tmp" "$out"
grep -B1 -A3 '"rule"' "$out/manifest.json"
