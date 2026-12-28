#!/bin/bash
# Builds the Flatpak of an example from the manifest of `uxide build gtk`, and starts it. Needs
#     apt install flatpak flatpak-builder xvfb xauth dbus clang lld pkg-config curl zstd
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build -q -p uxide-cli --locked
(cd examples/folio && ../../target/debug/uxide build gtk)
id=com.example.folio
cd "target/uxide/folio/gtk-release/flatpak/$(uname -m)"
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak-builder --user --install --install-deps-from=flathub --force-clean build $id.json
code=0
timeout 15 xvfb-run -a dbus-run-session -- flatpak run --user --socket=x11 $id || code=$?
# It ran until it was stopped.
[ $code = 124 ] || { echo "the app has ended with $code"; exit 1; }
flatpak uninstall --user -y $id
