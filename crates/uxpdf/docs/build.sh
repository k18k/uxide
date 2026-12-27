#!/bin/bash
# Makes the documentation of uxpdf and its playground: build.sh <folder>
# Needs mdBook, and the internet once, for the editor of the playground.
set -euo pipefail
cd "$(dirname "$0")/../../.."
out="$(mkdir -p "$1" && cd "$1" && pwd)"
work="target/uxpdf-docs"
mkdir -p "$work"

cargo run -q --locked -p uxpdf-playground -- book crates/uxpdf/docs/src "$work/src"
cp crates/uxpdf/docs/book.toml crates/uxpdf/docs/uxpdf.css "$work/"
mdbook build "$work" --dest-dir "$out"

mkdir -p "$out/playground"
cargo run -q --locked -p uxpdf-playground -- page "$out/playground/index.html"
rustup target add wasm32-unknown-unknown
CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_STRIP=true CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_PANIC=abort \
    RUSTFLAGS="-C link-arg=-zstack-size=8388608" \
    cargo build -q --release --locked -p uxpdf-playground --bin uxpdf-playground --target wasm32-unknown-unknown --target-dir "$work/wasm"
cp "$work/wasm/wasm32-unknown-unknown/release/uxpdf-playground.wasm" "$out/playground/"

# Monaco, the editor of VS Code. The same version as in playground/src/monaco.rs.
version=0.58.0
sum=2e3e6195f4f8cdd3391921bd5714c7b255a7c226c606f3ba77d32affef7399bd4291366789be3eb806542a5d7383eb4c1d1818d8e19ac7a847299341b65751d6
package="$work/monaco-$version.tgz"
[ -f "$package" ] || curl -fsSL --max-time 300 -o "$package" "https://registry.npmjs.org/monaco-editor/-/monaco-editor-$version.tgz"
found="$( (sha512sum "$package" 2>/dev/null || shasum -a 512 "$package") | cut -d ' ' -f 1)"
[ "$found" = "$sum" ] || { echo "the package of Monaco is not the one that was expected"; exit 1; }
tar -xzf "$package" -C "$out/playground" --strip-components 2 package/min/vs
tar -xzf "$package" -C "$out/playground/vs" --strip-components 1 package/LICENSE package/ThirdPartyNotices.txt
