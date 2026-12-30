#!/bin/bash
# The backend for Windows: that its switch keeps an app and a server apart, Clippy, and a text in
# a real window. Needs Windows 11 with the Windows App Runtime (https://aka.ms/windowsappsdk) and
# a shell such as Git Bash.
set -euo pipefail
cd "$(dirname "$0")/.."

fail() { echo "error: $*" >&2; exit 1; }
# Before the switch is on: it must not reach a server or a test of another kind.
winui() { cargo tree -p uxide --locked --prefix none "$@" | grep -c '^windows-core ' || true; }

echo "== Without the switch nothing needs WinUI, also not a server"
[ "$(winui)" = 0 ] || fail "a build without --cfg uxide_desktop depends on windows-core"
[ "$(winui --features server)" = 0 ] || fail "a server depends on windows-core"

# A folder of its own, or each build would throw away what the other one compiled.
export RUSTFLAGS="${RUSTFLAGS:-} --cfg uxide_desktop" CARGO_TARGET_DIR=target/desktop
[ "$(winui)" != 0 ] || fail "a build with --cfg uxide_desktop does not depend on windows-core"

echo "== A desktop app with a server in it does not compile"
if output=$(cargo check -p uxide --lib --features server --locked --color never 2>&1); then
    fail "--cfg uxide_desktop and the feature server compile together"
fi
grep -qF 'builds a desktop app, and the feature `server`' <<<"$output" || fail "the build failed with: $output"

echo "== Clippy"
cargo clippy -p uxide --lib --test windows --test targets --locked -- -D warnings

echo "== A window"
UXIDE_TEST=1 cargo test -p uxide --test windows --locked

echo "The backend for Windows is fine."
