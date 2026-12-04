#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PLUGIN_SRC="$REPO_ROOT/plugins/interaction-audit"
DIST_DIR="$REPO_ROOT/plugins/dist/interaction-audit"

(
  cd "$PLUGIN_SRC"
  cargo build --release --target wasm32-unknown-unknown
)

mkdir -p "$DIST_DIR"
cp "$PLUGIN_SRC/target/wasm32-unknown-unknown/release/interaction_audit.wasm" "$DIST_DIR/plugin.wasm"

if command -v sha256sum >/dev/null 2>&1; then
  HASH="$(sha256sum "$DIST_DIR/plugin.wasm" | awk '{print $1}')"
else
  HASH="$(shasum -a 256 "$DIST_DIR/plugin.wasm" | awk '{print $1}')"
fi

node -e "
const fs = require('fs');
const m = JSON.parse(fs.readFileSync(process.argv[1], 'utf8'));
m.sha256 = process.argv[2];
fs.writeFileSync(process.argv[3], JSON.stringify(m, null, 2) + '\n');
" "$PLUGIN_SRC/plugin.json" "$HASH" "$DIST_DIR/plugin.json"

echo "Built interaction-audit plugin -> $DIST_DIR (sha256: $HASH)"
