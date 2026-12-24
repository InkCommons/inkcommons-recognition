# M2.11 run environment: sourced by launch.sh from WORK/repo, never by hand.
# julia and rustc on PATH may be juliaup or rustup shims that read their
# settings from HOME, so the real binaries are resolved first and put first
# on PATH. Every cache and temporary file then stays inside WORK, with its
# own Julia depot and the ml/Manifest.toml staged from the tested local
# environment. One thread per process everywhere (BLAS, OpenMP, Rayon).
set -euo pipefail
umask 077
julia_bin=$(julia --startup-file=no -e 'print(Sys.BINDIR)')
rust_bin=$(rustc --print sysroot)/bin
# Without rustup (for example a Nix shell), cargo is not in the sysroot.
[ -x "$rust_bin/cargo" ] || rust_bin=$(dirname "$(readlink -f "$(command -v cargo)")")
[ -x "$julia_bin/julia" ] && [ -x "$rust_bin/cargo" ] || { echo "no julia or cargo binary" >&2; exit 1; }
export PATH="$rust_bin:$julia_bin:$PATH"
top=$(cd .. && pwd)
export HOME="$PWD" XDG_CACHE_HOME="$top/.cache" XDG_CONFIG_HOME="$top/.config" XDG_DATA_HOME="$top/.local/share" TMPDIR="$top/tmp"
export JULIA_DEPOT_PATH="$top/.julia:" CARGO_HOME="$top/.cargo" CARGO_TARGET_DIR="$PWD/target" JULIA_NUM_PRECOMPILE_TASKS=2
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 CARGO_BUILD_JOBS=4 RAYON_NUM_THREADS=1
mkdir -p "$TMPDIR" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$top/.julia" "$CARGO_HOME"
