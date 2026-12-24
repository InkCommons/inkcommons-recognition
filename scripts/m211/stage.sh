#!/usr/bin/env bash
# M2.11: stage the training host's work directory locally (no remote access;
# scripts/m211/README.md gives the transfer and launch steps).
#
#   scripts/m211/stage.sh STAGE MAIN_CHECKOUT M28_CHECKOUT M29_CHECKOUT
#
#   STAGE          new local directory, copied as is to the training host
#   MAIN_CHECKOUT  checkout holding models/m24c/lm and, under data/generated,
#                  m24c/tablet, m24c/nluk.txt, m26b/special, plucoll (NLUK v1,
#                  copied as converted: its manifest is pinned) and
#                  plucoll-sessions (inkcorpus --plucoll-nluk-sessions)
#   M28_CHECKOUT   checkout of the M2.8 run: data/generated/m28 and m27b
#   M29_CHECKOUT   checkout of the M2.9 run: data/generated/m29 and the
#                  delayed checkpoints models/m29/{7,17,27}/delayed
#
# Copies a clean clone of HEAD to STAGE/repo with the tested
# ml/Manifest.toml, the public (PluColl, CC BY 4.0) and synthetic (MIT)
# inputs and the three M2.9 delayed checkpoints (hashes checked against the
# rule), then writes STAGE/inputs.sha256 and STAGE/COMMIT. Only the ink a set
# is read for is staged; every index stays, since the loaders check them all.
# The PluColl test ink is never staged: the test is read once, later, on the
# maintainer's signal. Refuses any private path, any ink outside
# data/generated and the committed fixtures, and more than 3 GB.
set -euo pipefail
[ $# = 4 ] || { sed -n 2,23p "$0" >&2; exit 2; }
stage=$1 main=$2 m28=$3 m29=$4
here=$(cd "$(dirname "$0")/../.." && pwd)
for d in "$main" "$m28" "$m29"; do
  case "$(cd "$d" && pwd)" in *inkcommons-private*|*/captures*) echo "private path refused: $d" >&2; exit 1 ;; esac
done
git -C "$here" diff --quiet HEAD || { echo "commit first: the run must use a clean HEAD" >&2; exit 1; }
[ -f "$here/ml/Manifest.toml" ] || { echo "no ml/Manifest.toml: instantiate and test the Julia environment first" >&2; exit 1; }
commit=$(git -C "$here" rev-parse HEAD)
mkdir "$stage"
stage=$(cd "$stage" && pwd)
git clone --quiet --no-hardlinks "$here" "$stage/repo"
git -C "$stage/repo" checkout --quiet --detach "$commit"
git -C "$stage/repo" remote remove origin
cp "$here/ml/Manifest.toml" "$stage/repo/ml/Manifest.toml"
g=data/generated
copy() { # source destination-relative-to-repo [split whose ink is kept]...
  local src=$1 dst=$stage/repo/$2 split skip=()
  shift 2
  [ -e "$src" ] || { echo "missing input: $src" >&2; exit 1; }
  if [ $# -gt 0 ]; then
    for split in train valid test; do
      [[ " $* " == *" $split "* ]] || skip+=(--exclude "/$split/*/[0-9]*/")
    done
  fi
  mkdir -p "$(dirname "$dst")"
  if [ -d "$src" ]; then rsync -a "${skip[@]}" "$src/" "$dst/"; else cp -a "$src" "$dst"; fi
}
copy "$main/$g/m24c/tablet" "$g/m24c/tablet"
copy "$main/$g/m24c/nluk.txt" "$g/m24c/nluk.txt"
copy "$main/$g/m26b/special" "$g/m26b/special"
copy "$main/$g/plucoll" "$g/plucoll" train valid
copy "$main/$g/plucoll-sessions" "$g/plucoll-sessions" train valid
mkdir -p "$stage/repo/models/m24c/lm"
cp -a "$main"/models/m24c/lm/{fr-4.lm,en-4.lm,fr.lex,en.lex,run.json} "$stage/repo/models/m24c/lm/"
copy "$m28/$g/m28/robust" "$g/m28/robust" train
for c in broken print mouse numeric-eval; do copy "$m28/$g/m28/$c" "$g/m28/$c" valid test; done
copy "$m28/$g/m27b/numeric" "$g/m27b/numeric" train
for c in robust numeric special; do copy "$m29/$g/m29/$c" "$g/m29/$c" train; done
for c in digits accents shapes; do copy "$m29/$g/m29/$c" "$g/m29/$c" valid test; done
declare -A start=([7]=de0643d3a2098e76 [17]=a5fa4e068bb22aa5 [27]=a9fca0f86f48871a)
for seed in 7 17 27; do
  d=models/m29/$seed/delayed
  mkdir -p "$stage/repo/$d"
  cp -a "$m29/$d"/{model.safetensors,model.alphabet.txt,run.json} "$stage/repo/$d/"
  sha=$(sha256sum "$stage/repo/$d/model.safetensors" | cut -c1-16)
  [ "$sha" = "${start[$seed]}" ] || { echo "seed $seed: start checkpoint $sha is not the M2.9 delayed one" >&2; exit 1; }
done
# No PluColl test ink, and no ink outside data/generated but the committed (synthetic) fixtures.
[ -z "$(find "$stage/repo/$g/plucoll/test" -name '*.inkml' -print -quit)" ] || { echo "PluColl test ink staged" >&2; exit 1; }
unexpected=$(cd "$stage/repo" && comm -23 <(find . -path ./data/generated -prune -o -name '*.inkml' -print | sed 's|^./||' | sort) \
  <(git ls-files '*.inkml' | sort) | head -1)
[ -z "$unexpected" ] || { echo "unexpected ink outside data/generated: $unexpected" >&2; exit 1; }
(cd "$stage" && find . -path ./repo/.git -prune -o -type f ! -name inputs.sha256 -print0 | sort -z |
  xargs -0 sha256sum) > "$stage/inputs.sha256"
! grep -q -e inkcommons-private -e /captures/ "$stage/inputs.sha256" || { echo "private path staged" >&2; exit 1; }
echo "$commit" > "$stage/COMMIT"
bytes=$(du -sb "$stage" | cut -f1)
(( bytes <= 3000000000 )) || { echo "staged $bytes bytes, above 3 GB" >&2; exit 1; }
echo "$(wc -l < "$stage/inputs.sha256") files, $(du -sh "$stage" | cut -f1) ($bytes bytes), commit $commit"
