#!/bin/bash
# The backend for the Mac: Clippy, every Swift file of the modules, and an app that checks itself in
# a real window. Needs a Mac with Xcode. The window is transparent, so it does not get in the way.
# What it has shown is in tests/mac/target/pictures. With --show the app stays, to be looked at.
set -euo pipefail
cd "$(dirname "$0")/.."

fail() { echo "error: $*" >&2; exit 1; }
[ "$(uname)" = Darwin ] || fail "an app for the Mac can only be built on a Mac"
target=aarch64-apple-ios-macabi
rustup target add "$target" >/dev/null 2>&1

if [ "${1:-}" != --show ]; then
    echo "== Clippy"
    cargo clippy -p uxide -p tour -p gallery -p weather -p cart -p todos -p shopping -p courier -p folio \
        --lib --target "$target" --locked -- -D warnings
fi

echo "== The command"
cargo build -q -p uxide-cli --locked
uxide=$(cargo metadata --format-version 1 --no-deps | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')/debug/uxide

echo "== An app in a window"
cd tests/mac
export CARGO_TARGET_DIR=$PWD/target
mkdir -p target
python3 server.py "$PWD/target/pictures" >target/address &
server=$!
trap 'kill $server' EXIT
until address=$(grep http target/address); do sleep 0.1; done
if [ "${1:-}" = --show ]; then
    "$uxide" run mac --env SERVER="$address" --env SHOW=1
    exit
fi
"$uxide" run mac --env SERVER="$address" || fail "see above; the last picture is target/pictures/failed.png"
echo "The backend for the Mac is fine."
