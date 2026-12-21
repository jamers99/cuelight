#!/usr/bin/env bash
# Build the Linux download from this checkout (uncommitted changes included):
#
#   target/dist/cuelight/                    the program (`cuelight`) and its screens (`ui/`)
#   target/dist/cuelight-linux-x86_64.tar.gz the same, as a release attaches it for mise
#
# `mise run install` builds this and runs `cuelight install` from it. CI builds
# releases with it too.
set -euo pipefail
cd "$(dirname "$0")/.."

(cd ui && { [ -d node_modules ] || npm ci --no-audit --no-fund; } && npm run build)
cargo build --release -p app --features tauri/custom-protocol

dist=target/dist
rm -rf "$dist/cuelight"
mkdir -p "$dist/cuelight"
cp target/release/cuelight-app "$dist/cuelight/cuelight"
cp -r ui/dist "$dist/cuelight/ui"
tar czf "$dist/cuelight-linux-x86_64.tar.gz" -C "$dist/cuelight" cuelight ui
echo "$dist/cuelight-linux-x86_64.tar.gz"
