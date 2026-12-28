#!/bin/bash
# Builds packages of an example for this computer's processor, installs each in the systems it is
# for, and starts the app there on a screen that nobody sees. Needs Docker, and
#     apt install clang lld pkg-config curl zstd
# Names of images after it try only those.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build -q -p uxide-cli --locked
(cd examples/folio && ../../target/debug/uxide build gtk)
packages=$PWD/target/uxide/folio/gtk-release
id=com.example.folio

images=("$@")
if [ ${#images[@]} = 0 ]; then
    # The oldest that is promised, and the newest of each family.
    images=(ubuntu:22.04 ubuntu:24.04 debian:12 debian:13 fedora:latest opensuse/tumbleweed:latest)
    # Arch itself has no build for ARM.
    [ "$(uname -m)" != x86_64 ] || images+=(archlinux:latest)
fi

inside='
set -e
cd /packages
case $1 in
    ubuntu:* | debian:*)
        export DEBIAN_FRONTEND=noninteractive
        apt-get update -q
        apt-get install -q -y --no-install-recommends ./*.deb xvfb xauth dbus
        remove="apt-get remove -y" ;;
    fedora:*)
        dnf install -y --setopt=install_weak_deps=False ./*.rpm xorg-x11-server-Xvfb xorg-x11-xauth dbus-daemon
        remove="dnf remove -y" ;;
    opensuse/*)
        zypper --non-interactive refresh
        zypper --non-interactive install --no-recommends --allow-unsigned-rpm ./*.rpm xvfb-run dbus-1-daemon
        remove="zypper --non-interactive remove" ;;
    archlinux:*)
        pacman -Syu --noconfirm --needed xorg-server-xvfb xorg-xauth dbus
        pacman -U --noconfirm ./*.pkg.tar.gz
        remove="pacman -R --noconfirm" ;;
esac
# It runs until it is stopped, which gives 124. An app that cannot start ends before that.
code=0
GTK_A11Y=none timeout 10 xvfb-run -a dbus-run-session -- $2 || code=$?
[ $code = 124 ] || { echo "the app has ended with $code"; exit 1; }
$remove $2
[ ! -e /usr/bin/$2 ] && [ ! -e /usr/share/$2 ] || { echo "something of the app is left"; exit 1; }
'

logs=$(mktemp -d)
trap 'rm -rf "$logs"' EXIT
for image in "${images[@]}"; do
    docker run --rm -v "$packages:/packages:ro" "$image" bash -c "$inside" - "$image" "$id" \
        >"$logs/${image//[\/:]/-}" 2>&1 &
    jobs+=("$! $image")
done
failed=0
for job in "${jobs[@]}"; do
    read -r number image <<<"$job"
    if wait "$number"; then
        echo "ok       $image"
    else
        echo "FAILED   $image"
        tail -40 "$logs/${image//[\/:]/-}"
        failed=1
    fi
done
exit $failed
