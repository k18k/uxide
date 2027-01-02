#!/bin/bash
# Checks what CI checks: format, Clippy for every platform, tests, docs.
# Missing Rust targets are installed. Clippy does not link, so no Mac is needed.
set -euo pipefail
cd "$(dirname "$0")/.."

targets=(wasm32-unknown-unknown aarch64-linux-android aarch64-apple-ios-sim aarch64-apple-ios-macabi)
rustup target add "${targets[@]}" wasm32-wasip1

step() { printf '\n== %s\n' "$*"; "$@"; }

step cargo fmt --all --check
step cargo run -q -p uxide-cli --locked -- fmt --check
step cargo clippy --workspace --all-targets --locked -- -D warnings
for target in "${targets[@]}"; do
    step cargo clippy -p uxide -p tour -p gallery -p weather -p cart -p todos -p shopping -p kitchen-sink --lib --target "$target" --locked -- -D warnings
    # Courier is for computers, so scripts/mac.sh and scripts/gtk.sh have it. A browser has no folder of the user.
    [ "$target" = wasm32-unknown-unknown ] || step cargo clippy -p folio --lib --target "$target" --locked -- -D warnings
done
step cargo test --workspace --locked
# Patches: the framework with them, inside of a package too, and the same screens compiled
# and from a package. The pictures of both on a phone: see tests/patches/phone.
for target in wasm32-unknown-unknown aarch64-linux-android aarch64-apple-ios-sim wasm32-wasip1; do
    step cargo clippy -p uxide --features patchable --lib --target "$target" --locked -- -D warnings
done
step cargo fmt --manifest-path tests/mac/Cargo.toml --check
# Every step of `uxide test`, without a device; scripts/mac.sh does the same on a Mac.
step cargo fmt --manifest-path tests/driver/Cargo.toml --check
step cargo test --manifest-path tests/driver/Cargo.toml --locked
# An app and its server in one project, and nothing of the server in the app.
step cargo fmt --manifest-path demo-live/Cargo.toml --check
step cargo clippy --manifest-path demo-live/Cargo.toml --all-targets --locked -- -D warnings
step cargo test --manifest-path demo-live/Cargo.toml --locked
step cargo fmt --manifest-path tests/rpc/Cargo.toml --all --check
step cargo clippy --manifest-path tests/rpc/Cargo.toml --all-targets --locked -- -D warnings
step scripts/rpc.sh
step cargo fmt --manifest-path tests/patches/Cargo.toml --all --check
step cargo clippy --manifest-path tests/patches/Cargo.toml --workspace --all-targets --locked -- -D warnings
step cargo test --manifest-path tests/patches/Cargo.toml --workspace --locked
# uxpdf with everything that is off without a feature, and as a module.
step cargo clippy -p uxpdf --all-targets --all-features --locked -- -D warnings
step cargo clippy -p uxpdf --no-default-features --target wasm32-unknown-unknown --locked -- -D warnings
step cargo test -p uxpdf --all-features --locked
step cargo test -p uxv --locked
# Its playground as a module, and the pictures in its documentation.
step cargo clippy -p uxpdf-playground --target wasm32-unknown-unknown --locked -- -D warnings
step cargo run -q -p uxpdf-playground --locked -- book crates/uxpdf/docs/src target/uxpdf-docs/src
# The playground is a program of its own and not in the workspace.
step cargo fmt --manifest-path playground/Cargo.toml --check
step cargo clippy --manifest-path playground/Cargo.toml --all-targets --locked -- -D warnings
step cargo test --manifest-path playground/Cargo.toml --locked
# So is the sender for messages of a server.
step cargo fmt --manifest-path docs/send-push/Cargo.toml --check
step cargo clippy --manifest-path docs/send-push/Cargo.toml --all-targets --locked -- -D warnings
step cargo test --manifest-path docs/send-push/Cargo.toml --locked
# Links between the pages, and what programs read of them.
step python3 scripts/docs.py
# Every element and module has a row in the table of what works where.
step python3 scripts/support.py --check
step python3 scripts/website.py
# The recording demo and examples/gallery hold the same app.
step python3 demo/make-steps.py gallery
export RUSTDOCFLAGS="-D warnings"
step cargo doc -p uxide -p uxide-macros -p uxpdf -p uxpdf-macros -p uxv -p uxv-macros --no-deps --locked

# The apps that `uxide new --template` creates.
step scripts/templates.sh

# Nothing that the smallest app does not use may be in it.
step scripts/size.sh

# The app for the Mac, which checks itself in a real window, and the Swift and Kotlin of every module.
if [ "$(uname)" = Darwin ]; then
    step scripts/mac.sh
    step cargo fmt --manifest-path tests/native/Cargo.toml --check
    step scripts/native.sh ios
    if [ -d "${ANDROID_HOME:-$HOME/Library/Android/sdk}" ]; then
        step scripts/native.sh android
    else
        printf '\nThe Kotlin of the modules was NOT compiled: there is no Android SDK.\n'
    fi
fi

# The backend for Windows. Its crates are plain Rust, so Clippy needs no Windows; scripts/windows.sh
# opens a window there.
rustup target add x86_64-pc-windows-msvc
step env RUSTFLAGS="--cfg uxide_windows" CARGO_TARGET_DIR=target/windows \
    cargo clippy -p uxide --lib --test windows --test windows_app --target x86_64-pc-windows-msvc --locked -- -D warnings
# The app that uses everything has a card for what is missing there.
step env RUSTFLAGS="--cfg uxide_windows" CARGO_TARGET_DIR=target/windows \
    cargo clippy -p kitchen-sink --lib --target x86_64-pc-windows-msvc --locked -- -D warnings

# The backend for Linux: Clippy, and clicks in a window. Its crates look for GTK also when
# they are only checked, so another computer cannot do it.
if [ "$(uname)" = Linux ] && pkg-config --exists gtk4 libsoup-3.0 2>/dev/null; then
    step scripts/gtk.sh
    printf '\nAll checks passed.\n'
else
    printf '\nAll checks passed, but the backend for Linux was NOT checked: it needs Linux with\n'
    printf '    apt install libgtk-4-dev libsoup-3.0-dev xvfb dbus\n'
fi
