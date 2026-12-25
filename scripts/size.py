"""Lists what an app built for the web contains; see size.sh."""

import collections
import pathlib
import re
import sys

# In bytes, before wasm-bindgen and compression. Raise it with a reason: every
# app gets larger by that much.
LIMIT = 380_000


def number(data, at):
    result = shift = 0
    while True:
        byte = data[at]
        at += 1
        result |= (byte & 127) << shift
        shift += 7
        if byte < 128:
            return result, at


def functions(data):
    """The name and the size of every function."""
    at, imported, sizes, names = 8, 0, [], {}
    while at < len(data):
        section = data[at]
        length, start = number(data, at + 1)
        at = start + length
        if section == 2:
            count, place = number(data, start)
            for _ in range(count):
                for _ in range(2):
                    size, place = number(data, place)
                    place += size
                kind = data[place]
                place += 1
                if kind == 0:
                    imported += 1
                    _, place = number(data, place)
                elif kind in (1, 2):
                    place += kind == 1
                    flags, place = number(data, place)
                    _, place = number(data, place)
                    if flags & 1:
                        _, place = number(data, place)
                else:
                    place += 2
        elif section == 10:
            count, place = number(data, start)
            for _ in range(count):
                size, place = number(data, place)
                sizes.append(size)
                place += size
        elif section == 0:
            size, place = number(data, start)
            title = data[place : place + size]
            place += size
            while title == b"name" and place < at:
                kind = data[place]
                size, inside = number(data, place + 1)
                place = inside + size
                if kind == 1:
                    count, inside = number(data, inside)
                    for _ in range(count):
                        index, inside = number(data, inside)
                        size, inside = number(data, inside)
                        names[index] = data[inside : inside + size].decode()
                        inside += size
    return [(names.get(index + imported, "?"), size) for index, size in enumerate(sizes)]


data = open(sys.argv[1], "rb").read()
found = functions(data)
code = sum(size for _, size in found)
print(f"{code:,} bytes of code in {len(found):,} functions; the limit is {LIMIT:,}")

unwanted = collections.Counter()
for name, size in found:
    if element := re.search(r"5uxide3web\d+build_(?!elements?\d*(?:17h|B|0|N|$))([a-z_]+?)(?:17h[0-9a-f]{16}E|$|B|0|N)", name):
        unwanted[element[1]] += size
if not any("5uxide3web" in name for name, _ in found):
    sys.exit("error: the functions have no names, so nothing can be checked")
if unwanted:
    sys.exit(f"error: the smallest app contains code for {', '.join(sorted(unwanted))}")
# The native half of a module comes with its name, so the name must not be there.
# Tests and the inspector are left out by the command itself.
folder = pathlib.Path(__file__).parent.parent / "modules"
firsts = [file.read_text().splitlines()[0] for file in folder.glob("*/web/*.js") if file.parts[-3] not in ("inspect", "testing")]
modules = {name for first in firsts for name in first.removeprefix("// For:").split()} | {"UxideCalls", "UxideContacts"}
if called := sorted(name for name in modules if name.encode() in data):
    sys.exit(f"error: the smallest app calls {', '.join(called)}")
if code > LIMIT:
    largest = sorted(found, key=lambda function: -function[1])[:15]
    print("\n".join(f"{size:>8,} {name[:110]}" for name, size in largest))
    sys.exit("error: the smallest app has grown over the limit")
