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
# With this variable an app prints what it otherwise only writes into the log of the system. That is
# where UIKit complains.
"$uxide" run mac --env SERVER="$address" --env OS_ACTIVITY_DT_MODE=YES 2>&1 | tee target/log | grep -Ev '^[0-9]{4}-[0-9]{2}-[0-9]{2} .* App\[' \
    || fail "see above; the last picture is target/pictures/failed.png"
# Not everything there is about us: AppKit and the network complain about themselves.
if grep -E 'App\[[0-9:a-z]+\] (\[(SwiftUI|LayoutConstraints|TableView|CollectionView|UICollectionView[A-Za-z]*|UIKit[A-Za-z]*|Layout|Views?|Presentation|Assert)\]|Warning|\*\*\*|-\[)' target/log \
    | grep -Ev 'Invalid returned hit test result|unrecognized keys|selectionView. now returns nil' >target/warnings; then
    cat target/warnings
    fail "UIKit complains about the app, see above"
fi

echo "== uxide test mac"
cd ../driver
"$uxide" test mac

echo "== Subscriptions, with a server that ends them every second"
env -u CARGO_TARGET_DIR ../../scripts/rpc.sh mac
echo "The backend for the Mac is fine."
