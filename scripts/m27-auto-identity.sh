#!/usr/bin/env bash
# M2.7 check: the default output type (auto) reads prose exactly as before.
#
# usage: scripts/m27-auto-identity.sh BUNDLE CORPUS OUT LEGACY_INKREC
#
# Runs the inkrec of this checkout and LEGACY_INKREC (built before M2.7) on
# the valid and test splits of a prose corpus (and the train split with the
# LM, about 3 000 more samples, some with digits) with the research preview
# settings, beam search without LM and greedy decoding. Compares the
# hypotheses byte for byte. Prints differing samples, split by whether the
# reference contains a digit, and exits 1 if a reference without digits
# reads differently. CORPUS comes from:
#   inksynth --config data/synth/default.toml --texts data/texts.toml \
#     --seed 42 --limit 4000 --out CORPUS
set -euo pipefail
if [[ $# != 4 ]]; then
    echo "usage: $0 BUNDLE CORPUS OUT LEGACY_INKREC" >&2
    exit 2
fi
bundle=$1 corpus=$2 out=$3 legacy=$4
inkrec=target/release/inkrec
(cd "$bundle" && sha256sum --quiet --check SHA256SUMS)
mkdir -p "$(dirname "$out")"
mkdir "$out"
status=0
for config in lm beam greedy; do
    splits=(valid test)
    case $config in
        lm) flags=(--beam 4 --lm "$bundle/lm" 4 0.35 1.5 1.0) splits+=(train) ;;
        beam) flags=(--beam 16) ;;
        greedy) flags=() ;;
    esac
    for split in "${splits[@]}"; do
        for side in new legacy; do
            bin=$inkrec
            [[ $side == legacy ]] && bin=$legacy
            "$bin" batch "$bundle/model.safetensors" "$corpus" "$split" \
                "$out/$config-$split-$side" --mark-order strokes "${flags[@]}" > /dev/null
        done
        refs=$out/$config-$split-new/refs.tsv
        # id, reference, new, legacy for every differing hypothesis.
        paste "$refs" "$out/$config-$split-new/hyps.tsv" "$out/$config-$split-legacy/hyps.tsv" |
            awk -F '\t' '$4 != $6 {print $1 "\t" $2 "\t" $4 "\t" $6}' > "$out/$config-$split.diff"
        samples=$(wc -l < "$refs")
        digits=$(grep -cP '^\d+\t.*\d' "$refs" || true)
        changed=$(wc -l < "$out/$config-$split.diff")
        changed_prose=$(awk -F '\t' '$2 !~ /[0-9]/' "$out/$config-$split.diff" | wc -l)
        printf '%s\t%s\tsamples=%d\twith_digits=%d\tchanged=%d\tchanged_without_digits=%d\n' \
            "$config" "$split" "$samples" "$digits" "$changed" "$changed_prose"
    done
done | tee "$out/summary.txt"
grep -q 'changed_without_digits=[1-9]' "$out/summary.txt" && status=1
exit $status
