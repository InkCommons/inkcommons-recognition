#!/usr/bin/env bash
# Package the frozen M2.5 checkpoint from the repository root. No network access.
set -euo pipefail
umask 077
if [[ $# != 3 ]]; then
    echo "usage: $0 CHECKPOINT_DIR LM_DIR NEW_OUTPUT_DIR" >&2
    exit 2
fi
model=$1
lm=$2
out=$(realpath -m -- "$3")
if [[ $out != "$(pwd -P)"/models/* ]]; then
    echo "Choose a fresh output directory under models/" >&2
    exit 1
fi

# Stage only inference inputs. The source directories also contain private
# evaluation files and resources for other decoder configurations.
mkdir -p -- "$(dirname "$out")"
stage=$(mktemp -d "$(dirname "$out")/.preview.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
mkdir "$stage/lm"
cp -- "$model"/model.{safetensors,alphabet.txt} "$stage/"
cp -- "$lm"/{en-4.lm,fr-4.lm,run.json} "$stage/lm/"
cp docs/models/m2.5-research-preview.md "$stage/README.md"
cp LICENSE "$stage/LICENSE"
cat >> "$stage/LICENSE" <<'NOTICE'

The MIT licence above applies to the InkCommons weights and accompanying
model files. Retain the following training data attribution.

PluColl, L. Schomaker et al., NICI/HP 1994, Zenodo 7894283
https://doi.org/10.5281/zenodo.7894283
Creative Commons Attribution 4.0 International (CC BY 4.0)
https://creativecommons.org/licenses/by/4.0/

We selected and pseudonymised samples, converted them to InkML, reconstructed
timing and flipped Y on working copies for training and evaluation. The
original dataset remains under CC BY 4.0. No handwriting is bundled.
NOTICE

(
    cd "$stage"
    # Check the copied bytes against M2.4d before issuing the release manifest.
    sha256sum -c - <<'HASHES'
7e200d346d6b86a0ca2376a314a8caf0cbdbed212b7410d3cd3304c421d45669  model.safetensors
1901880b3fe77d0e58fa06d7ca9c3b0ba8700be48b329818a0d55c7c8a7d6231  model.alphabet.txt
2d53e7af2e08c7309b2a335cd645fda1766395a162db6f207e69aa1bbe3539d3  lm/en-4.lm
34f6780021750194f4d3807ec12df0dd698030660124cb261b4f5cd8b59b6474  lm/fr-4.lm
d20f97301cf468486c6374a33991738155014e116e7c9e9dff2d55c95a01e324  lm/run.json
HASHES
    sha256sum LICENSE README.md lm/{en-4.lm,fr-4.lm,run.json} model.{alphabet.txt,safetensors} > SHA256SUMS
    sha256sum --check --quiet SHA256SUMS
)
# Never merge the release with pre-existing files.
mkdir -- "$out"
mv "$stage"/* "$out/"
