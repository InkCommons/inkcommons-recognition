# M8.11 remote training: source from <workdir>/repo. Keeps every cache and
# temporary file inside the work directory. On GEEKR9, run inside
# `nix shell nixpkgs#julia-bin` (see README.md); elsewhere any Julia 1.10+.
set -euo pipefail
umask 077
top=$(cd .. && pwd)
export HOME="$top" XDG_CACHE_HOME="$top/.cache" XDG_CONFIG_HOME="$top/.config" XDG_DATA_HOME="$top/.local/share" TMPDIR="$top/tmp"
export JULIA_DEPOT_PATH="$top/.julia:" JULIA_NUM_PRECOMPILE_TASKS=2 OMP_NUM_THREADS=1
mkdir -p "$top/tmp" "$top/.cache" "$top/.config" "$top/.local/share" "$top/.julia"
