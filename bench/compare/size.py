#!/usr/bin/env python3
"""Fails when the Uxide app of this folder has grown over its limit.

    bench/compare/size.py android|ios

For weekly.yml, and scripts/ios-release.sh on a Mac: it builds a whole app for a phone, which is too slow for every
push. scripts/size.sh checks the smallest app there.
"""

import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))

import common

# In bytes, compressed, for one phone. Raise it with a reason: users download it.
# On 27 December 2026 the app had 2,283,043 and 1,539,036. The rest is room for
# other versions of Rust, Xcode and the NDK on the computer that builds it.
LIMITS = {"android": 2_400_000, "ios": 1_620_000}

name = sys.argv[1] if len(sys.argv) == 2 else ""
if name not in LIMITS:
    sys.exit("usage: size.py android|ios")
common.prepare(["uxide"])
command = common.uxide()
if name == "android":
    import android

    android.build("uxide", command, is_clean=False)
    size = android.sizes("uxide", "arm64-v8a")["download"]
else:
    import ios

    ios.build("uxide", command, is_clean=False)
    size = ios.sizes(ios.archive(None, "uxide"))["download"]
limit = LIMITS[name]
print(f"{size:,} bytes to download on {name}; the limit is {limit:,}")
if size > limit:
    sys.exit("error: the app has grown over the limit")
if size < limit * 0.9:
    print("It has become much smaller: lower the limit in bench/compare/size.py.")
