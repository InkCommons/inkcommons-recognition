#!/usr/bin/env bash
# M2.7 baseline: read the numeric evaluation corpus with a frozen model in
# several output types and score CER per character class.
#
# usage: scripts/m27-baseline.sh BUNDLE CORPUS OUT [LEGACY_INKREC]
#
# BUNDLE is the research preview (model.safetensors, model.alphabet.txt, lm/).
# CORPUS comes from:
#   inksynth --config data/synth/default.toml --texts data/texts-numeric-eval.toml \
#     --seed 42 --limit 4000 --out CORPUS
# LEGACY_INKREC, if given, is an inkrec built before M2.7 (LM scores digits
# like any scalar). It runs the preview settings once more for comparison.
# Writes OUT/summary.tsv and OUT/run.txt. Single threaded, about 3 minutes.
set -euo pipefail
if [[ $# != 3 && $# != 4 ]]; then
    echo "usage: $0 BUNDLE CORPUS OUT [LEGACY_INKREC]" >&2
    exit 2
fi
bundle=$1 corpus=$2 out=$3 legacy=${4:-}
inkrec=target/release/inkrec
(cd "$bundle" && sha256sum --quiet --check SHA256SUMS)
test -x "$inkrec"
mkdir -p "$(dirname "$out")"
mkdir "$out"

lm=(--beam 4 --lm "$bundle/lm" 4 0.35 1.5 1.0)
run() { # name binary flags...
    local name=$1 bin=$2
    shift 2
    for split in train valid test; do
        "$bin" batch "$bundle/model.safetensors" "$corpus" "$split" "$out/$name/$split" \
            --mark-order strokes "$@"
    done
}
run auto-lm "$inkrec" --output-type auto "${lm[@]}"
run auto "$inkrec" --output-type auto --beam 16
run number "$inkrec" --output-type number --beam 16
run inline-math "$inkrec" --output-type inline-math --beam 16
if [[ -n $legacy ]]; then
    run legacy-lm "$legacy" "${lm[@]}"
fi

# Number-only references: what the number type can emit.
printf 'config\tsplit\tlanguage\tsubset\tclass\terrors\tchars\tcer\n' > "$out/summary.tsv"
for dir in "$out"/*/*/; do
    name=$(basename "$(dirname "$dir")") split=$(basename "$dir")
    for lang in all fr en; do
        group=$dir$([[ $lang == all ]] || echo "$lang/")
        grep -P '^\d+\t[0-9 ,.+-]+$' "$group/refs.tsv" > "$group/refs-number.tsv" || true
        for subset in all number; do
            refs=$group/refs.tsv
            [[ $subset == number ]] && refs=$group/refs-number.tsv
            "$inkrec" score-classes "$refs" "$group/hyps.tsv" | tail -n +2 |
                sed "s/^/$name\t$split\t$lang\t$subset\t/"
        done
    done
done >> "$out/summary.tsv"
{
    echo "bundle $(cd "$bundle" && sha256sum model.safetensors lm/fr-4.lm lm/en-4.lm | tr '\n' ' ')"
    echo "corpus_manifest $(sha256sum < "$corpus/manifest.json" | cut -d' ' -f1)"
    echo "inkrec $(git rev-parse HEAD) dirty=$(git status --porcelain | wc -l)"
    [[ -n $legacy ]] && echo "legacy $(sha256sum < "$legacy" | cut -d' ' -f1)"
} > "$out/run.txt"
echo "wrote $out/summary.tsv"
