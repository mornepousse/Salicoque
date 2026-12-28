#!/bin/sh
# Construit la version web dans dist/web. Demande la cible wasm32-unknown-unknown
# et wasm-bindgen, à la même version que dans Cargo.lock.
set -eu
cd "$(dirname "$0")/.."
cible=${CARGO_TARGET_DIR:-target}
cargo build --release --locked --target wasm32-unknown-unknown
rm -rf dist/web
wasm-bindgen --target web --no-typescript --out-dir dist/web "$cible/wasm32-unknown-unknown/release/salicoque.wasm"
if command -v wasm-opt >/dev/null; then
  wasm-opt -O3 -o dist/web/petit.wasm dist/web/salicoque_bg.wasm
  mv dist/web/petit.wasm dist/web/salicoque_bg.wasm
fi
cp web/index.html assets/icone.png dist/web/
ls -l dist/web
