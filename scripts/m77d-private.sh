#!/usr/bin/env bash
# M7.7d private check, local only. Runs only if ml/scripts/m77d_select.jl
# decided "test". Reads the private captures, writes everything under
# ~/inkcommons-private/runs/m77d (mode 700), and prints aggregates only:
# no word, reference or hypothesis is printed or written in the repository.
#
#   scripts/m77d-private.sh MODELS_ROOT GATES_JSON
#
# MODELS_ROOT/SEED/model.safetensors are the three offline models; each
# seed is scored at its own validation λ and LM weight (N = 4) from
# GATES_JSON. Three sets, reported separately:
#   maintainer  ~/inkcommons-private/captures/2026-12-18 (50 French words)
#   digits      ~/inkcommons-private/captures/2026-12-18-digits (2 captures;
#               truths "1234567" for 12-43-07 and "8910" for 12-44-08)
#   cc          ~/inkcommons-private/captures/2026-12-18-cc/zip (29 French
#               words; evaluation only, never training, see its CONSENT.md)
set -euo pipefail
models=$1 gates=$2
cd "$(dirname "$0")/.."
inkrec=$PWD/target/release/inkrec
online=$PWD/models/m27b/release/m2.7b-candidate/model.safetensors
lm=$PWD/models/m24c/lm
priv=$HOME/inkcommons-private
out=$priv/runs/m77d
[ "$(jq -r .decision "$gates")" = test ] || { echo "gates did not pass, no private check" >&2; exit 1; }
umask 077
mkdir -p "$out"
chmod 700 "$out"

# Digits: references and links to the captures, inside the private tree.
digits=$out/digits-input
mkdir -p "$digits"
ln -sfn "$priv/captures/2026-12-18-digits/inkcommons-2026-12-18T12-43-07.inkml" "$digits/d1.inkml"
ln -sfn "$priv/captures/2026-12-18-digits/inkcommons-2026-12-18T12-44-08.inkml" "$digits/d2.inkml"
printf 'd1\t1234567\nd2\t8910\n' > "$digits/refs.tsv"

declare -A sets=([maintainer]=$priv/captures/2026-12-18 [digits]=$digits [cc]=$priv/captures/2026-12-18-cc/zip)
printf 'set\tseed\tsystem\tsamples\tchar_errors\tchars\texact\ttop4\toracle\n' > "$out/summary.tsv"
for seed in 7 17 27; do
  lambda=$(jq -r ".per_seed[\"$seed\"].selection.lambda" "$gates")
  weight=$(jq -r ".per_seed[\"$seed\"].selection.lm_weight" "$gates")
  for set in maintainer digits cc; do
    dir=$out/$seed/$set
    rm -rf "$dir"
    mkdir -p "$out/$seed"
    nice -n 19 "$inkrec" fuse "$online" "$models/$seed/model.safetensors" "${sets[$set]}" refs.tsv \
      "$dir" --n 4 --lm "$lm" --language fr > /dev/null
    "$inkrec" fuse-score "$dir" --lambda "$lambda" --lm-weight "$weight" > "$dir/score.tsv"
    # Aggregate rows only: columns 2.. of the first table (system onwards).
    sed '/^$/q' "$dir/score.tsv" | tail -n +2 | grep -v '^$' |
      awk -F'\t' -v set="$set" -v seed="$seed" 'BEGIN{OFS="\t"} {print set, seed, $2, $3, $4, $5, $10, $11, $12}' \
      >> "$out/summary.tsv"
  done
done
column -t -s $'\t' "$out/summary.tsv"
