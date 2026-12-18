# M2.8 on GEEKR9: source from ~/inkcommons-m28/repo inside
# `nix shell nixpkgs#julia-bin nixpkgs#cargo nixpkgs#rustc nixpkgs#gcc nixpkgs#git`.
# Keeps every cache and temporary file inside ~/inkcommons-m28.
set -euo pipefail
umask 077
export NIX_CONFIG="experimental-features = nix-command flakes
max-jobs = 1
cores = 4"
export HOME="$PWD" XDG_CACHE_HOME="$PWD/.cache" XDG_CONFIG_HOME="$PWD/.config" XDG_DATA_HOME="$PWD/.local/share" TMPDIR="$PWD/tmp"
export JULIA_DEPOT_PATH="$PWD/.julia:" CARGO_HOME="$PWD/.cargo" JULIA_NUM_PRECOMPILE_TASKS=3 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 CARGO_BUILD_JOBS=4 RAYON_NUM_THREADS=1
mkdir -p tmp .cache .config .local/share .julia .cargo
