#!/usr/bin/env python3
"""Writes the lists of packages that apps for Linux are linked with, one for each processor.

`uxide build gtk` downloads them and compares their digests, so that an app that is built on a new
system runs on older ones too. They come from Ubuntu 22.04 as it was released, which never changes:
glibc 2.35, GTK 4.6 and libsoup 3.0. Nothing of them is in an app.

Run it only to move to another release: that ends the support for older systems.
"""

import gzip
import re
import sys
import urllib.request
from pathlib import Path

RELEASE = "jammy"
WANTED = ["libgtk-4-dev", "libsoup-3.0-dev", "libsqlite3-dev", "libfontconfig-dev", "libc6-dev", "libgcc-11-dev"]
PLACES = {
    "x86_64": ("amd64", "http://archive.ubuntu.com/ubuntu"),
    "aarch64": ("arm64", "http://ports.ubuntu.com/ubuntu-ports"),
    "armv7": ("armhf", "http://ports.ubuntu.com/ubuntu-ports"),
}
# What no linker looks at: programs, data and texts.
LEFT_OUT = re.compile(
    r"^(python|perl|gir1|fonts-|systemd|dbus$|dbus-|debconf|dpkg|adduser|passwd|tzdata|ucf|sensible|mime|xdg|"
    r"hicolor|adwaita|humanity|ubuntu-|gsettings|glib-networking|dconf|libpam|init|session|bubblewrap|"
    r"sgml|xml-core|pkg-config|linux-libc|rpcsvc|coreutils|libjs|libgstreamer|libgst|media-types|sed|gcc|g\+\+|cpp|"
    r"build-essential|make$|icu-devtools|gobject-introspection|libgirepository|libdpkg|libllvm|libstdc\+\+-|"
    r"lib(a|t|l|hwa|ub)san|libitm|libgomp|libisl|libmpc|libmpfr|libsensors|libdrm|libgtk-3|libdazzle|libsysprof-ui|"
    r"libegl-mesa|libglx-mesa|libgl1-mesa|libicu-dev|libpcrecpp|xorg-sgml|xtrans|libvulkan-dev|libpolkit)"
    r"|(-bin|-bin-.*|-data|-common|-doc|-tools|-utils|-dev-tools|-runtime|-schemas|-mod-.*|-drivers|-services)$"
)


def packages(architecture, server):
    found, provided = {}, {}
    for part in ("main", "universe"):
        address = f"{server}/dists/{RELEASE}/{part}/binary-{architecture}/Packages.gz"
        with urllib.request.urlopen(address) as answer:
            text = gzip.decompress(answer.read()).decode()
        for block in text.split("\n\n"):
            fields = dict(line.split(": ", 1) for line in block.split("\n") if ": " in line and line[0] != " ")
            if "Package" in fields:
                found.setdefault(fields["Package"], fields)
                for name in names(fields.get("Provides", "")):
                    provided.setdefault(name[0], fields["Package"])
    return found, provided


def names(field):
    """The alternatives of each entry, without versions."""
    entries = [entry for entry in field.split(",") if entry.strip()]
    return [[re.split(r"[ (:]", one.strip())[0] for one in entry.split("|")] for entry in entries]


def main():
    folder = Path(__file__).parent.parent / "crates/uxide-cli/templates/gtk"
    folder.mkdir(parents=True, exist_ok=True)
    for processor, (architecture, server) in PLACES.items():
        known, provided = packages(architecture, server)
        todo, taken = list(WANTED), {}
        while todo:
            name = todo.pop()
            name = name if name in known else provided.get(name)
            if name is None or name in taken or LEFT_OUT.search(name):
                continue
            taken[name] = known[name]
            depends = names(known[name].get("Depends", "")) + names(known[name].get("Pre-Depends", ""))
            for entry in depends:
                todo.append(next((one for one in entry if one in known or one in provided), entry[0]))
        lines = [f"{taken[name]['SHA256']} {taken[name]['Filename']}" for name in sorted(taken)]
        size = sum(int(package["Size"]) for package in taken.values())
        (folder / f"{processor}.txt").write_text(server + "\n" + "\n".join(lines) + "\n")
        print(f"{processor}: {len(lines)} packages, {size / 1e6:.0f} MB", file=sys.stderr)


if __name__ == "__main__":
    main()
