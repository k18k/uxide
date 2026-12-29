#!/bin/bash
# On a Mac, before a release: a new app built for a real iPhone, without signing, and the size of a
# whole app. scripts/check.sh has the rest that needs a Mac.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD

[ "$(uname)" = Darwin ] || { echo "error: this needs a Mac with Xcode" >&2; exit 1; }
rustup target add aarch64-apple-ios
cargo build -q -p uxide-cli --locked
folder=$(mktemp -d)
"$root/target/debug/uxide" new "$folder/my-app"
cd "$folder/my-app"
# The framework as it is here, not the last version on crates.io.
cargo add -q uxide --path "$root"
"$root/target/debug/uxide" build ios
app=$(find target/uxide -path "*Release-iphoneos/App.app/App")
# What the App Store wants to know about it.
plutil -lint "$(dirname "$app")/PrivacyInfo.xcprivacy"
# The app must hold its own code, not point at a library on this computer.
if otool -L "$app" | tail -n +2 | grep -v -E "^\s+(/usr/lib|/System)/"; then
    echo "error: the app needs a library that no iPhone has" >&2
    exit 1
fi
cd "$root"
# A whole app, with a list, a form and charts, must not grow unnoticed.
python3 bench/compare/size.py ios
echo "The app for an iPhone is fine."
