#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT_DIR"

if [[ ! -d node_modules ]]; then
  npm ci
fi

cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run check
npm test
npm run tauri -- build --target aarch64-apple-darwin "$@"

APP_PATH="$ROOT_DIR/target/aarch64-apple-darwin/release/bundle/macos/Macsniff.app"
if [[ ! -d "$APP_PATH" ]]; then
  echo "Build finished, but $APP_PATH was not found." >&2
  exit 1
fi

echo "Built: $APP_PATH"
