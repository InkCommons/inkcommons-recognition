# M2.10 on WULFENIX: source from ~/inkcommons-m210/repo. Julia, cargo,
# rustc and gcc come from the host (NixOS, no nix shell needed). julia and
# rustc on PATH are juliaup and rustup shims that read their settings
# from HOME, so the real binaries are resolved first, with the owner's
# settings, and put first on PATH: the shims never run inside the run.
# Keeps every cache and temporary file inside ~/inkcommons-m210, with its
# own Julia depot (the owner's depot and its older registry are not used)
# and the ml/Manifest.toml staged from the tested local environment.
set -euo pipefail
umask 077
julia_bin=$(julia --startup-file=no -e 'print(Sys.BINDIR)')
rust_bin=$(rustc --print sysroot)/bin
[ -x "$julia_bin/julia" ] && [ -x "$rust_bin/cargo" ] || { echo "no julia or cargo binary" >&2; exit 1; }
export PATH="$rust_bin:$julia_bin:$PATH"
top=$(cd .. && pwd)
export HOME="$top" XDG_CACHE_HOME="$top/.cache" XDG_CONFIG_HOME="$top/.config" XDG_DATA_HOME="$top/.local/share" TMPDIR="$top/tmp"
export JULIA_DEPOT_PATH="$top/.julia:" CARGO_HOME="$top/.cargo" JULIA_NUM_PRECOMPILE_TASKS=3
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 CARGO_BUILD_JOBS=4 RAYON_NUM_THREADS=1
mkdir -p "$TMPDIR" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$top/.julia" "$CARGO_HOME"
export CARGO_TARGET_DIR="$PWD/target"
