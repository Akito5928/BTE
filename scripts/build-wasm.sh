#!/usr/bin/env bash
# Builds the BTE WebAssembly module and its JavaScript bindings into web/src/wasm/.
#
# Requirements:
#   - Rust with the wasm32-unknown-unknown target   (rustup target add wasm32-unknown-unknown)
#   - wasm-bindgen CLI whose version matches the `wasm-bindgen` crate in Cargo.lock
#       cargo install wasm-bindgen-cli --version <same version> --locked
#   - optional: a recent binaryen `wasm-opt` with WASM_OPT=1 (smaller output)
set -euo pipefail
cd "$(dirname "$0")/.."

want="$(awk '/^name = "wasm-bindgen"$/{getline; gsub(/[^0-9.]/,"",$0); print; exit}' Cargo.lock)"
have="$(wasm-bindgen --version 2>/dev/null | awk '{print $2}' || true)"
if [ -z "$have" ]; then
  echo "error: wasm-bindgen CLI not found. Install it with: cargo install wasm-bindgen-cli --version $want --locked" >&2
  exit 1
fi
if [ "$have" != "$want" ]; then
  echo "error: wasm-bindgen CLI is $have but Cargo.lock needs $want. Run: cargo install wasm-bindgen-cli --version $want --locked --force" >&2
  exit 1
fi

# Size-optimised release build, only for the wasm target (the CLI's profile is untouched).
CARGO_PROFILE_RELEASE_OPT_LEVEL=s \
CARGO_PROFILE_RELEASE_LTO=true \
CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
CARGO_PROFILE_RELEASE_PANIC=abort \
CARGO_PROFILE_RELEASE_DEBUG=0 \
cargo build -p bte-wasm --release --target wasm32-unknown-unknown --locked

out=web/src/wasm
rm -rf "$out"
wasm-bindgen --target web --out-dir "$out" --out-name bte_wasm \
  target/wasm32-unknown-unknown/release/bte_wasm.wasm

# Optional size optimisation: WASM_OPT=1 scripts/build-wasm.sh
# Needs a recent binaryen (version 119 or newer); older releases corrupt the
# reference-types tables that current Rust emits, so it is off by default.
if [ "${WASM_OPT:-0}" = "1" ] && command -v wasm-opt >/dev/null 2>&1; then
  wasm-opt -Oz --all-features -o "$out/bte_wasm_bg.wasm.opt" "$out/bte_wasm_bg.wasm" \
    && mv "$out/bte_wasm_bg.wasm.opt" "$out/bte_wasm_bg.wasm"
fi

ls -la "$out"
