#!/usr/bin/env bash
# M2.12: stage the training host's work directory locally (no remote access;
# scripts/m212/README.md gives the transfer and launch steps).
#
#   scripts/m212/stage.sh STAGE MAIN_CHECKOUT M28_CHECKOUT M29_CHECKOUT M211_RUNS VIEWS POPULATION
#
#   STAGE          new local directory, copied as is to the training host
#   MAIN_CHECKOUT  checkout holding models/m24c/lm and, under data/generated,
#                  m24c/tablet, m24c/nluk.txt, m26b/special, plucoll (NLUK v1,
#                  copied as converted: its manifest is pinned) and
#                  plucoll-sessions
#   M28_CHECKOUT   checkout of the M2.8 run: data/generated/m28 and m27b
#   M29_CHECKOUT   checkout of the M2.9 run: data/generated/m29 and the
#                  delayed checkpoints models/m29/{7,17,27}/delayed, the
#                  start of every arm but I-SA (amendment 1; the seed-27 one
#                  is also the read-back model of the coherence checks)
#   M211_RUNS      the M2.11 runs directory: SEED/SA/ holds the start of
#                  I-SA for that seed (public and synthetic data only)
#   VIEWS          the inkcorpus --plucoll-nluk-m212 corpus; only its valid
#                  split (valid-cross) is staged
#   POPULATION     the population file of [population] (inksynth
#                  population-profile; pooled PluColl training writers only)
#
# Copies a clean clone of HEAD to STAGE/repo with the tested
# ml/Manifest.toml and the public (PluColl, CC BY 4.0) and synthetic (MIT)
# inputs, the start checkpoints to models/m212-start/SEED and
# models/m212-start-sa/SEED (kind, seed and hash prefix to STAGE/start.tsv,
# checked against the rule), the population file to data/generated/m212,
# then writes STAGE/inputs.sha256 and STAGE/COMMIT. The pools are generated on
# the host. The PluColl test ink is never staged. Refuses any private path,
# any ink outside data/generated and the committed fixtures, a population
# file with per-writer values, and more than 3 GB.
set -euo pipefail
[ $# = 7 ] || { sed -n 2,32p "$0" >&2; exit 2; }
stage=$1 main=$2 m28=$3 m29=$4 m211=$5 views=$6 population=$7
here=$(cd "$(dirname "$0")/../.." && pwd)
for d in "$main" "$m28" "$m29" "$m211" "$views" "$(dirname "$population")"; do
  case "$(cd "$d" && pwd)" in *inkcommons-private*|*/captures*) echo "private path refused: $d" >&2; exit 1 ;; esac
done
git -C "$here" diff --quiet HEAD || { echo "commit first: the run must use a clean HEAD" >&2; exit 1; }
[ -f "$here/ml/Manifest.toml" ] || { echo "no ml/Manifest.toml: instantiate and test the Julia environment first" >&2; exit 1; }
grep -q '"format": *"inkcommons-synth-population"' "$population" && grep -q '"per_writer_values": *false' "$population" ||
  { echo "$population is not a pooled inksynth population file" >&2; exit 1; }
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
copy "$views" "$g/plucoll-m212" valid
mkdir -p "$stage/repo/models/m24c/lm"
cp -a "$main"/models/m24c/lm/{fr-4.lm,en-4.lm,fr.lex,en.lex,run.json} "$stage/repo/models/m24c/lm/"
copy "$m28/$g/m28/robust" "$g/m28/robust" train
for c in broken print mouse numeric-eval; do copy "$m28/$g/m28/$c" "$g/m28/$c" valid test; done
copy "$m28/$g/m27b/numeric" "$g/m27b/numeric" train
for c in robust numeric special; do copy "$m29/$g/m29/$c" "$g/m29/$c" train; done
for c in digits accents shapes; do copy "$m29/$g/m29/$c" "$g/m29/$c" valid test; done
# The read-back model of the coherence checks ([coherence] read_model_sha256).
d=models/m29/27/delayed
mkdir -p "$stage/repo/$d"
cp -a "$m29/$d"/{model.safetensors,model.alphabet.txt,run.json} "$stage/repo/$d/"
read_sha=$(sha256sum "$stage/repo/$d/model.safetensors" | cut -d' ' -f1)
grep -q "read_model_sha256 = \"$read_sha\"" "$here/eval/thresholds/m2.12-styles.toml" ||
  { echo "$d is not the read-back model of the rule" >&2; exit 1; }
: > "$stage/start.tsv"
for seed in 7 17 27; do
  for kind in m212-start m212-start-sa; do
    src=$m29/models/m29/$seed/delayed
    [ $kind = m212-start-sa ] && src=$m211/$seed/SA
    d=models/$kind/$seed
    mkdir -p "$stage/repo/$d"
    cp -a "$src"/{model.safetensors,model.alphabet.txt} "$stage/repo/$d/"
    printf '%s\t%s\t%s\n' "$kind" "$seed" "$(sha256sum "$stage/repo/$d/model.safetensors" | cut -c1-16)" >> "$stage/start.tsv"
  done
done
# Amendment 1 of the rule: start hashes and the valid-cross index.
while read -r kind seed prefix; do
  key=start_sha256_prefix
  [ $kind = m212-start-sa ] && key=i_sa_start_sha256_prefix
  grep -q "^$key = .*\b$seed = \"$prefix\"" "$here/eval/thresholds/m2.12-styles.toml" ||
    { echo "$kind/$seed ($prefix) is not the rule's start" >&2; exit 1; }
done < "$stage/start.tsv"
sha256sum "$stage/repo/$g/plucoll-m212/valid/en/index.jsonl" | grep -q "^ae6996effcc44ae7" ||
  { echo "$views is not the rule's valid-cross view" >&2; exit 1; }
mkdir -p "$stage/repo/$g/m212"
cp "$population" "$stage/repo/$g/m212/population.json"
# No PluColl test ink, and no ink outside data/generated but the committed (synthetic) fixtures.
for c in plucoll plucoll-m212; do
  [ -z "$(find "$stage/repo/$g/$c/test" -name '*.inkml' -print -quit 2>/dev/null)" ] || { echo "PluColl test ink staged" >&2; exit 1; }
done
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
echo "start checkpoints: $(tr '\n\t' '  ' < "$stage/start.tsv")"
