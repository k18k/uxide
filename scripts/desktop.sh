#!/bin/bash
# The backend for Linux: that its switch keeps an app and a server apart, Clippy, and clicks
# in a real window. Needs GTK 4 and a screen, also a virtual one:
#     apt install libgtk-4-dev xvfb dbus
set -euo pipefail
cd "$(dirname "$0")/.."

fail() { echo "error: $*" >&2; exit 1; }
# Before the switch is on: it must not reach a server or a test of another kind.
gtk() { cargo tree -p uxide --locked --target x86_64-unknown-linux-gnu --prefix none "$@" | grep -c '^gtk4 ' || true; }

echo "== Without the switch nothing needs GTK, also not a server"
[ "$(gtk)" = 0 ] || fail "a build without --cfg uxide_desktop depends on GTK"
[ "$(gtk --features server)" = 0 ] || fail "a server depends on GTK"

# A folder of its own, or each build would throw away what the other one compiled.
export RUSTFLAGS="${RUSTFLAGS:-} --cfg uxide_desktop" CARGO_TARGET_DIR=target/desktop
[ "$(gtk)" != 0 ] || fail "a build with --cfg uxide_desktop does not depend on GTK"

echo "== A desktop app with a server in it does not compile"
if output=$(cargo check -p uxide --lib --features server --locked --color never 2>&1); then
    fail "--cfg uxide_desktop and the feature server compile together"
fi
# For this reason and no other.
grep -qF 'builds a desktop app, and the feature `server`' <<<"$output" || fail "the build failed with: $output"
[ "$(grep -c '^error' <<<"$output")" = 2 ] || fail "there are other errors too: $output"

echo "== Clippy"
cargo clippy -p uxide --lib --tests --locked -- -D warnings

echo "== Tests, and clicks in a window"
run=()
[ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ] || run=(xvfb-run --auto-servernum)
[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ] || run+=(dbus-run-session --)
cargo test -p uxide --lib --locked linux::
output=$("${run[@]}" cargo test -p uxide --test linux --locked 2>&1) || fail "the counter failed: $output"
# What does nothing yet says so in the terminal, and only once.
for silent in '`background` of `View` does nothing' 'the module `Keys` is not there yet'; do
    [ "$(grep -cF "$silent" <<<"$output")" = 1 ] || fail "the terminal does not say once: $silent
$output"
done
! grep -E 'NOT checked|CRITICAL' <<<"$output" || fail "see above"

echo "The backend for Linux is fine."
