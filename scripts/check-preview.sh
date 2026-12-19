#!/usr/bin/env bash
# Integration test for the M2.5 release using local, approved corpora.
set -euo pipefail
umask 077
if [[ $# != 5 ]]; then
    echo "usage: $0 BUNDLE PLUCOLL TABLET M22_EXPANDED NEW_RESULTS_DIR" >&2
    exit 2
fi
bundle=$1
out=$(realpath -m -- "$5")
if [[ $out != "$(pwd -P)"/data/generated/* ]]; then
    echo "Keep private results under data/generated/" >&2
    exit 1
fi
(cd "$bundle" && sha256sum --check SHA256SUMS)
sha256sum --check - <<HASHES
2fc12a0cc53e84d23e420e98189da8edf76407abb4e286fc12ba7f61feeecec6  $2/manifest.json
ce7e3397ce42741d389356a8ff235aa3e9a7fabc90927d5b21ee232ed034b612  $3/manifest.json
e788a3bf9b947db40f6404c8b1b7568d13d2b61e63860c26688b8459f213e191  $4/manifest.json
HASHES

mkdir -p "$(dirname "$out")"
mkdir "$out"
batch() {
    target/release/inkrec batch "$bundle/model.safetensors" "$2" test "$out/$1" \
        --beam 4 --lm "$bundle/lm" 4 0.35 1.5 1.0
}
batch real "$2"
batch tablet "$3"
batch original "$4"

# Compare exact counts from the M2.4d recommendation, before rounding rates.
for view in real/{en,nl} tablet/{fr,en} original/{fr,en}; do
    dir="$out/$view"
    target/release/inkrec score "$dir/refs.tsv" "$dir/hyps.tsv" > "$dir/scores.tsv"
    awk -F '\t' -v view="$view" 'NR > 1 && $2 != "separator" {print view, $2, $3, $4, $5, $6, $8, $9}' "$dir/scores.tsv"
done > "$out/counts.txt"
# View, variant, samples, missing, character edits/total, word edits/total.
diff -u - "$out/counts.txt" <<'EXPECTED'
real/en strict 315 0 312 2232 197 315
real/en lenient 315 0 311 2232 197 315
real/nl strict 315 0 289 2232 195 315
real/nl lenient 315 0 289 2232 195 315
tablet/fr strict 500 0 147 7771 116 1232
tablet/fr lenient 500 0 87 7442 74 1279
tablet/en strict 500 0 107 7518 72 1343
tablet/en lenient 500 0 98 7214 70 1365
original/fr strict 500 0 185 7771 145 1232
original/fr lenient 500 0 79 7442 68 1279
original/en strict 500 0 92 7518 63 1343
original/en lenient 500 0 84 7214 61 1365
EXPECTED
echo "All six M2.4d test views match (strict and lenient)."
