#!/usr/bin/env bash
# Run the pinned Binaryen wasm-opt (ADR 0050). Usage: scripts/wasm-opt.sh ARGS...
#
# Binaryen is a build tool under Apache-2.0
# (https://github.com/WebAssembly/binaryen/blob/version_133/LICENSE). It
# rewrites the modules but none of its code is linked into them. The release
# archive is downloaded once into the cache and checked against its SHA-256.
# Set WASM_OPT to an existing wasm-opt of the same version to skip the download.
set -euo pipefail
version=133
if [[ -z ${WASM_OPT:-} ]]; then
    case "$(uname -sm)" in
    "Linux x86_64")
        arch=x86_64-linux
        sha=2dc9c7813f5375db93d96ead4b78222fcc3e2677bbb832297af4797782a37489
        ;;
    "Linux aarch64")
        arch=aarch64-linux
        sha=89c07ea56faf38d0fbecf36ca8ec0721756716185f265b568e133d427f299bf8
        ;;
    *)
        echo "no pinned Binaryen archive for $(uname -sm); set WASM_OPT" >&2
        exit 1
        ;;
    esac
    dir=${XDG_CACHE_HOME:-$HOME/.cache}/inkcommons/binaryen-version_$version-$arch
    WASM_OPT=$dir/bin/wasm-opt
    if [[ ! -x $WASM_OPT ]]; then
        mkdir -p "$dir"
        archive=$dir.tar.gz
        curl -fsSL -o "$archive" \
            "https://github.com/WebAssembly/binaryen/releases/download/version_$version/binaryen-version_$version-$arch.tar.gz"
        echo "$sha  $archive" | sha256sum -c --quiet
        tar -xzf "$archive" -C "$dir" --strip-components=1
        rm -f -- "$archive"
    fi
fi
found=$("$WASM_OPT" --version)
if [[ $found != "wasm-opt version $version "* ]]; then
    echo "expected wasm-opt version $version, found: $found" >&2
    exit 1
fi
exec "$WASM_OPT" "$@"
