#!/usr/bin/env bash
# Compile les guests JS/Python/Rust DSL en wasm32-wasip1 → engine/assets/
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
ASSETS="$ROOT/engine/assets"
mkdir -p "$ASSETS"

if ! rustc --print target-list 2>/dev/null | grep -qx 'wasm32-wasip1'; then
  echo "Cible wasm32-wasip1 absente — essayez: rustup target add wasm32-wasip1" >&2
  echo "(sinon Docker: docker compose -f deploy/docker-compose.yml build engine)" >&2
  exit 1
fi

ONLY="${1:-}"

# Respecte CARGO_TARGET_DIR (souvent $ROOT/target en monorepo).
find_wasm() {
  local guest_dir="$1"
  local underscored="$2" # e.g. js_runtime.wasm
  local dashed="$3"      # e.g. js-runtime.wasm
  local candidates=(
    "${CARGO_TARGET_DIR:-}/wasm32-wasip1/release/${underscored}"
    "${CARGO_TARGET_DIR:-}/wasm32-wasip1/release/${dashed}"
    "$ROOT/target/wasm32-wasip1/release/${underscored}"
    "$ROOT/target/wasm32-wasip1/release/${dashed}"
    "$guest_dir/target/wasm32-wasip1/release/${underscored}"
    "$guest_dir/target/wasm32-wasip1/release/${dashed}"
  )
  local p
  for p in "${candidates[@]}"; do
    if [[ -n "$p" && -f "$p" ]]; then
      echo "$p"
      return 0
    fi
  done
  return 1
}

copy_wasm() {
  local guest_dir="$1"
  local underscored="$2"
  local dashed="$3"
  local dest="$4"
  local src
  src="$(find_wasm "$guest_dir" "$underscored" "$dashed")" || {
    echo "WASM introuvable après build ($underscored / $dashed)" >&2
    exit 1
  }
  cp -f "$src" "$dest"
}

build_js() {
  echo "==> JS guest"
  local dir="$ROOT/engine/guests/js"
  ( cd "$dir" && cargo build --release --target wasm32-wasip1 )
  copy_wasm "$dir" "js_runtime.wasm" "js-runtime.wasm" "$ASSETS/js_runtime.wasm"
  echo "    → $ASSETS/js_runtime.wasm"
}

build_py() {
  echo "==> Python guest (long)"
  local dir="$ROOT/engine/guests/py"
  ( cd "$dir" && cargo build --release --target wasm32-wasip1 )
  copy_wasm "$dir" "py_runtime.wasm" "py-runtime.wasm" "$ASSETS/py_runtime.wasm"
  echo "    → $ASSETS/py_runtime.wasm"
}

build_rust() {
  echo "==> Rust DSL guest"
  local dir="$ROOT/engine/guests/rust"
  ( cd "$dir" && cargo build --release --target wasm32-wasip1 )
  copy_wasm "$dir" "rust_runtime.wasm" "rust-runtime.wasm" "$ASSETS/rust_runtime.wasm"
  echo "    → $ASSETS/rust_runtime.wasm"
}

case "$ONLY" in
  js) build_js ;;
  py|python) build_py ;;
  rust) build_rust ;;
  "")
    build_js
    build_py
    build_rust
    ;;
  *)
    echo "Usage: $0 [js|py|rust]" >&2
    exit 1
    ;;
esac
echo "OK"
