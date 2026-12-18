#!/usr/bin/env bash
# M7.7: online + offline fusion. Decode one split with both readers and score.
#
#   scripts/m77-fusion.sh valid OUT          # decode validation, then run the frozen grid
#   scripts/m77-fusion.sh test OUT L4 W4 L16 W16   # decode test, score with the frozen choice
#
# Frozen rule (committed before any validation score existed):
#   - views and weights on validation: PluColl NLUK English 0.4; synthetic tablet
#     native fr, en; tablet after-the-letter fr, en; special words fr, en: 0.1 each;
#   - objective: weighted strict CER of the fused top-1 over the union of both
#     N-best lists, separately for N = 4 and N = 16;
#   - grid: lambda in 0 0.05 0.1 0.15 0.2 0.3 0.4 0.5 0.75 1, LM weight in
#     0.2 0.35 0.5, word bonus 1.5 and character bonus 1.0 fixed;
#   - ties: smaller lambda, then LM weight closest to 0.35, then smaller LM weight.
#   lambda = 0 is in the grid, so fusion is chosen only if it beats the union
#   ranked by the online terms alone.
#
# Inputs, relative to the repository root (ignored paths, see the M7.7 report):
#   models/m24d/27/french/model.safetensors   online M2.4d preview
#   models/m7.4/output/model.safetensors      offline M7.4 research checkpoint
#   models/m24c/lm                            FR/EN character LMs
#   data/generated/{plucoll,m24c/tablet,m26b/special}
# Local CPU only: four jobs at most, nice 19, one BLAS-free thread each.
set -euo pipefail
split=$1
out=$2
inkrec=target/release/inkrec
# M7.7b: ONLINE, OFFLINE and LM override the M7.7 inputs.
online=${ONLINE:-models/m24d/27/french/model.safetensors}
offline=${OFFLINE:-models/m7.4/output/model.safetensors}
lm=${LM:-models/m24c/lm}
mkdir -p "$out"
jobs=()
for n in 4 16; do
  jobs+=("$n plucoll data/generated/plucoll"
         "$n tablet data/generated/m24c/tablet"
         "$n letter data/generated/m24c/tablet --letter-order"
         "$n special data/generated/m26b/special")
done
printf '%s\n' "${jobs[@]}" | xargs -P 4 -I{} bash -c '
  set -- {}
  n=$1 view=$2 corpus=$3; shift 3
  [ -e "'"$out"'/$n/$view/run.json" ] && exit 0
  mkdir -p "'"$out"'/$n"
  rm -rf "'"$out"'/$n/$view"
  nice -n 19 '"$inkrec"' fuse '"$online"' '"$offline"' "$corpus" '"$split"' "'"$out"'/$n/$view" \
    --n "$n" --lm '"$lm"' "$@"'

views() {
  local n=$1 s=$split
  echo "$out/$n/plucoll:$s/en=0.4" \
       "$out/$n/tablet:$s/fr=0.1" "$out/$n/tablet:$s/en=0.1" \
       "$out/$n/letter:$s/fr=0.1" "$out/$n/letter:$s/en=0.1" \
       "$out/$n/special:$s/fr=0.1" "$out/$n/special:$s/en=0.1"
}

if [ "$split" = valid ]; then
  for n in 4 16; do
    # shellcheck disable=SC2046
    $inkrec fuse-grid $(views $n) --lambdas 0,0.05,0.1,0.15,0.2,0.3,0.4,0.5,0.75,1 \
      --lm-weights 0.2,0.35,0.5 > "$out/grid-$n.tsv"
    tail -1 "$out/grid-$n.tsv"
    # Score every view at the selection (M7.7b gates, ml/scripts/m77b_select.jl).
    sel=$(tail -1 "$out/grid-$n.tsv")
    l=$(sed -E 's/.*lambda=([^\t]+).*/\1/' <<< "$sel")
    w=$(sed -E 's/.*lm_weight=([^\t]+).*/\1/' <<< "$sel")
    for view in plucoll tablet letter special; do
      $inkrec fuse-score "$out/$n/$view" --lambda "$l" --lm-weight "$w" > "$out/$n/$view/score.tsv"
    done
  done
else
  declare -A lambda=([4]=$3 [16]=$5) weight=([4]=$4 [16]=$6)
  for n in 4 16; do
    for view in plucoll tablet letter special; do
      $inkrec fuse-score "$out/$n/$view" --lambda "${lambda[$n]}" --lm-weight "${weight[$n]}" \
        --hyps "$out/$n/$view/hyps" > "$out/$n/$view/score.tsv"
    done
  done
fi
