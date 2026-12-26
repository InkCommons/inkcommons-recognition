#!/usr/bin/env bash
# M2.14: stage the training host's work directory locally (no remote access).
#
#   scripts/m214/stage.sh STAGE MAIN_CHECKOUT M28_CHECKOUT M29_CHECKOUT M212_RUNS M213_RUNS
#
#   STAGE          new local directory, copied as is to the training host
#   MAIN_CHECKOUT  checkout holding models/m24c/lm and, under data/generated,
#                  m24c/tablet, m24c/nluk.txt, m26b/special, plucoll (NLUK v1,
#                  copied as converted: its manifest is pinned) and
#                  plucoll-sessions
#   M28_CHECKOUT   checkout of the M2.8 run: data/generated/m28 and m27b
#   M29_CHECKOUT   checkout of the M2.9 run: data/generated/m29 and the
#                  delayed checkpoints models/m29/{7,17,27}/delayed (base, and
#                  with seed 27 the read-back model of the pools' coherence
#                  checks)
#   M212_RUNS      the M2.12 runs directory: SEED/I-SA/ is S0 and the start of
#                  S2c and S2 for that seed
#   M213_RUNS      the M2.13 runs directory: SEED/I/ is the arm I of M2.14
#
# Copies a clean clone of HEAD to STAGE/repo with the tested
# ml/Manifest.toml, the public (PluColl, CC BY 4.0) training ink and the
# synthetic (MIT) inputs, and the read checkpoints to models/m214-base/SEED,
# models/m214-isa/SEED and models/m214-i/SEED (kind, seed and hash prefix to
# STAGE/start.tsv, checked against [start] of the rule), then writes
# STAGE/inputs.sha256 and STAGE/COMMIT. Every checkpoint was trained on
# public and synthetic data only. The pools are generated on the host. No
# PluColl validation or test ink is staged (the PluColl indexes are, for
# their pinned hashes), nor any synthetic test split. Refuses any private
# path, any ink outside data/generated and the committed fixtures, and more
# than 3 GB.
set -euo pipefail
[ $# = 6 ] || { sed -n 2,29p "$0" >&2; exit 2; }
stage=$1 main=$2 m28=$3 m29=$4 m212=$5 m213=$6
here=$(cd "$(dirname "$0")/../.." && pwd)
rule=$here/eval/thresholds/m2.14-lines.toml
for d in "$main" "$m28" "$m29" "$m212" "$m213"; do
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
copy "$main/$g/m24c/tablet" "$g/m24c/tablet" train valid
copy "$main/$g/m24c/nluk.txt" "$g/m24c/nluk.txt"
copy "$main/$g/m26b/special" "$g/m26b/special" train valid
# PluColl: the training writers' ink only; the validation and test indexes
# stay for their pinned hashes, without ink.
copy "$main/$g/plucoll" "$g/plucoll" train
copy "$main/$g/plucoll-sessions" "$g/plucoll-sessions" train
mkdir -p "$stage/repo/models/m24c/lm"
cp -a "$main"/models/m24c/lm/{fr-4.lm,en-4.lm,fr.lex,en.lex,run.json} "$stage/repo/models/m24c/lm/"
copy "$m28/$g/m28/robust" "$g/m28/robust" train
for c in broken print mouse numeric-eval; do copy "$m28/$g/m28/$c" "$g/m28/$c" valid; done
copy "$m28/$g/m27b/numeric" "$g/m27b/numeric" train
for c in robust numeric special; do copy "$m29/$g/m29/$c" "$g/m29/$c" train; done
for c in digits accents shapes; do copy "$m29/$g/m29/$c" "$g/m29/$c" valid; done
# The read-back model of the pools' coherence checks (M2.12 [coherence]).
d=models/m29/27/delayed
mkdir -p "$stage/repo/$d"
cp -a "$m29/$d"/{model.safetensors,model.alphabet.txt,run.json} "$stage/repo/$d/"
read_sha=$(sha256sum "$stage/repo/$d/model.safetensors" | cut -d' ' -f1)
grep -q "read_model_sha256 = \"$read_sha\"" "$here/eval/thresholds/m2.12-styles.toml" ||
  { echo "$d is not the read-back model of the M2.12 pools" >&2; exit 1; }
: > "$stage/start.tsv"
for seed in 7 17 27; do
  for kind in base isa i; do
    case $kind in
      base) src=$m29/models/m29/$seed/delayed ;;
      isa) src=$m212/$seed/I-SA ;;
      i) src=$m213/$seed/I ;;
    esac
    d=models/m214-$kind/$seed
    mkdir -p "$stage/repo/$d"
    cp -a "$src"/{model.safetensors,model.alphabet.txt} "$stage/repo/$d/"
    printf '%s\t%s\t%s\n' "$kind" "$seed" "$(sha256sum "$stage/repo/$d/model.safetensors" | cut -c1-16)" >> "$stage/start.tsv"
  done
done
# [start] of the rule.
while read -r kind seed prefix; do
  case $kind in base) key=m29_sha256_prefix ;; isa) key=isa_sha256_prefix ;; i) key=m213_i_sha256_prefix ;; esac
  grep -q "^$key = .*\b$seed = \"$prefix\"" "$rule" || { echo "$kind/$seed ($prefix) is not the rule's checkpoint" >&2; exit 1; }
done < "$stage/start.tsv"
# No PluColl validation or test ink, no synthetic test split, and no ink
# outside data/generated but the committed (synthetic) fixtures.
for c in plucoll plucoll-sessions; do
  for s in valid test; do
    [ -z "$(find "$stage/repo/$g/$c/$s" -name '*.inkml' -print -quit 2>/dev/null)" ] ||
      { echo "PluColl $s ink staged" >&2; exit 1; }
  done
done
[ -z "$(find "$stage/repo/$g" -path '*/test/*' -name '*.inkml' -print -quit)" ] || { echo "a test split staged" >&2; exit 1; }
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
echo "read checkpoints: $(tr '\n\t' '  ' < "$stage/start.tsv")"
