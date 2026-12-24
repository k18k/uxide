#!/bin/bash
# Checks what CI checks: format, Clippy for every platform, tests, docs.
# Missing Rust targets are installed. The iOS part needs a Mac.
set -euo pipefail
cd "$(dirname "$0")/.."

targets=(wasm32-unknown-unknown aarch64-linux-android)
[ "$(uname)" = Darwin ] && targets+=(aarch64-apple-ios-sim)
rustup target add "${targets[@]}"

step() { printf '\n== %s\n' "$*"; "$@"; }

step cargo fmt --all --check
step cargo clippy --workspace --all-targets --locked -- -D warnings
for target in "${targets[@]}"; do
    step cargo clippy -p uxide -p tour -p gallery -p weather --target "$target" --locked -- -D warnings
done
step cargo test --workspace --locked
# The recording demo and examples/gallery hold the same app.
step python3 demo/make-steps.py gallery
export RUSTDOCFLAGS="-D warnings"
step cargo doc -p uxide -p uxide-macros --no-deps --locked

printf '\nAll checks passed.\n'
[ "$(uname)" = Darwin ] || echo "The iOS backend was not checked: that needs a Mac."
