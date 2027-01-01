#!/bin/bash
# An app and its server in one project, tests/rpc. Without an argument: that nothing of the server is
# in a build of the app, debug or release, for any target that this computer can build a library for.
#     scripts/rpc.sh web        the app listens to its server on real views: ios, android, web, mac
# TARGETS names some targets in place of all, for a quick run.
set -euo pipefail
cd "$(dirname "$0")/../tests/rpc"
export CARGO_TARGET_DIR=$PWD/target

fail() { echo "error: $*" >&2; exit 1; }

if [ $# -gt 0 ]; then
    cargo build -q --manifest-path ../../Cargo.toml -p uxide-cli --locked
    cargo build -q --locked --bin rpc_app
    # Its input ends with this script, see end_with_the_command in server.rs.
    target/debug/rpc_app >target/server.txt &
    server=$!
    trap 'kill $server' EXIT
    for _ in $(seq 100); do grep -q Listening target/server.txt && break; sleep 0.1; done
    grep -q Listening target/server.txt || fail "the server does not start"
    target/debug/uxide test "$@"
    echo "Subscriptions work on: $*"
    exit
fi

# A text in every piece of code that is for the server, and some of the framework.
marks=(MARK-query MARK-subscription MARK-function MARK-rule MARK-middleware MARK-crate "Sign in first" "Every call is a POST")
crates='^(only_server|hyper|tokio) '

has() { LC_ALL=C grep -qaF -- "$1" "$2"; }
tree() { cargo tree --locked --prefix none -e normal "$@"; }

mkdir -p "$CARGO_TARGET_DIR"
printf '#!/bin/sh\nwhile [ $# -gt 0 ]; do [ "$1" != -o ] || : >"$2"; shift; done\n' >"$CARGO_TARGET_DIR/no-linker"
chmod +x "$CARGO_TARGET_DIR/no-linker"

echo "== The server has all of it"
cargo test -q --locked
cargo build -q --locked --bin rpc_app
for mark in "${marks[@]}"; do has "$mark" target/debug/rpc_app || fail "the server lacks $mark: this check would find nothing"; done
[ "$(tree --target "$(rustc -vV | sed -n 's/^host: //p')" | grep -cE "$crates")" -ge 3 ] || fail "the server lacks its crates"

for target in ${TARGETS:-wasm32-unknown-unknown aarch64-linux-android aarch64-apple-ios aarch64-apple-ios-macabi}; do
    rustup target add "$target" >/dev/null 2>&1
    if tree --target "$target" | grep -E "$crates"; then fail "an app for $target needs a crate of the server"; fi
    # A static library needs no linker, but `uxide` is a shared one too, for hot reload. Nobody uses
    # that one here, so an empty file stands for it. For a browser there is a real linker.
    name=$(tr a-z- A-Z_ <<<"$target")
    [ "$target" = wasm32-unknown-unknown ] || export "CARGO_TARGET_${name}_LINKER=$CARGO_TARGET_DIR/no-linker"
    [ "$target" = wasm32-unknown-unknown ] && kind=cdylib file=rpc_app.wasm || kind=staticlib file=librpc_app.a
    for profile in debug release; do
        echo "== The app for $target, $profile"
        cargo rustc -q --locked --lib --crate-type "$kind" --target "$target" $([ $profile = debug ] || echo --release)
        app=target/$target/$profile/$file
        # The call is there, so this is the right file.
        for part in /rpc/ numbers unlock rename; do has "$part" "$app" || fail "the app lacks $part"; done
        for mark in "${marks[@]}"; do ! has "$mark" "$app" || fail "the app for $target has code of the server: $mark"; done
    done
done

# An app for Linux is for the same system as the server: the switch alone tells them apart.
if RUSTFLAGS="--cfg uxide_gtk" tree --target x86_64-unknown-linux-gnu | grep -E "$crates"; then
    fail "an app for Linux needs a crate of the server"
fi
echo "No app contains code of its server."
