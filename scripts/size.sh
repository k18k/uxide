#!/bin/bash
# An app pays only for what it uses: builds the smallest app for the web and
# fails if code of an element is in it that it does not have. The backends for
# iOS and Android are put together the same way, see crates/uxide/src/late.rs.
set -euo pipefail
cd "$(dirname "$0")/.."

rustup target add wasm32-unknown-unknown
CARGO_TARGET_DIR=target/size cargo build --manifest-path scripts/size/Cargo.toml --release --target wasm32-unknown-unknown
exec python3 scripts/size.py target/size/wasm32-unknown-unknown/release/smallest.wasm
