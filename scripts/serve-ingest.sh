#!/usr/bin/env bash
# Build and start the private upload page (inkinbox serve) in the foreground.
# Configuration: ~/.config/inkcommons/ingest.toml, or $INKCOMMONS_INGEST_CONFIG.
# See docs/data/ingest.md. Usage: scripts/serve-ingest.sh [--bind IP] [--port N]
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --quiet --locked --release -p inkcommons-inbox
exec target/release/inkinbox serve "$@"
