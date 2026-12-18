#!/usr/bin/env bash
# M2.8: stage the GEEKR9 work directory locally. Nothing here touches the
# remote host; scripts/m28/README.md gives the transfer and launch steps.
# Usage: scripts/m28/stage.sh STAGE MAIN_CHECKOUT
#   STAGE          new local directory, copied as is to ~/inkcommons-m28
#   MAIN_CHECKOUT  checkout holding models/m24c/lm, models/m27b and the
#                  M2.4c, M2.6b and PluColl corpora under data/generated
# Copies a clean clone of HEAD to STAGE/repo, the synthetic and real
# training inputs (approved, commercial-use data only) and the M2.7b
# checkpoints, then writes STAGE/inputs.sha256. Refuses any private path.
set -euo pipefail
[ $# = 2 ] || { sed -n 2,11p "$0" >&2; exit 2; }
stage=$1 main=$2
here=$(cd "$(dirname "$0")/../.." && pwd)
git -C "$here" diff --quiet HEAD || { echo "commit first: the run must use a clean HEAD" >&2; exit 1; }
commit=$(git -C "$here" rev-parse HEAD)
mkdir "$stage"
stage=$(cd "$stage" && pwd)
git clone --quiet --no-hardlinks "$here" "$stage/repo"
git -C "$stage/repo" checkout --quiet --detach "$commit"
git -C "$stage/repo" remote remove origin
g=data/generated
copy() { # source destination-relative-to-repo
  mkdir -p "$(dirname "$stage/repo/$2")"
  cp -a "$1" "$stage/repo/$2"
}
copy "$main/$g/m24c/tablet" "$g/m24c/tablet"
copy "$main/$g/m24c/nluk.txt" "$g/m24c/nluk.txt"
copy "$main/$g/m26b/special" "$g/m26b/special"
copy "$main/$g/plucoll" "$g/plucoll"
copy "$main/models/m24c/lm" models/m24c/lm
for seed in 7 17 27; do
  copy "$main/models/m27b/$seed/numeric-special" "models/m27b/$seed/numeric-special"
done
# Regenerated here, byte for byte, from committed configs.
for c in robust broken print mouse numeric-eval; do copy "$here/$g/m28/$c" "$g/m28/$c"; done
copy "$here/$g/m27b/numeric" "$g/m27b/numeric"
cp "$here/scripts/m28/env.sh" "$here/scripts/m28/watch.sh" "$stage/"
case "$(cd "$stage" && find . -name '*.inkml' | grep -v -e '^./repo/data/generated/' -e '^./repo/eval/fixtures/' | head -1)" in
  "") ;; *) echo "unexpected ink outside data/generated" >&2; exit 1 ;;
esac
(cd "$stage" && find . -path ./repo/.git -prune -o -type f ! -name inputs.sha256 -print0 | sort -z |
  xargs -0 sha256sum) > "$stage/inputs.sha256"
! grep -q -e inkcommons-private -e /captures/ "$stage/inputs.sha256" || { echo "private path staged" >&2; exit 1; }
echo "$commit" > "$stage/COMMIT"
echo "$(wc -l < "$stage/inputs.sha256") files, $(du -sh "$stage" | cut -f1), commit $commit"
