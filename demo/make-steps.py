#!/usr/bin/env python3
"""Writes a demo's steps from its annotated app.

    demo/make-steps.py gallery

`demo/<name>/app.rs` is the finished app. A line `//# 3..` opens a part that
exists from step 3 on, `//# 1..2` one that exists in steps 1 and 2, and a
bare `//#` closes it. Each step becomes `demo/<name>/steps/<n>-<title>/`,
holding the files the demo types in that step: `src/lib.rs`, and in the
steps listed in NATIVE, the native code of `examples/<name>/`. The last step
must equal `examples/<name>/src/lib.rs`: a change belongs in both files.
"""
import pathlib
import shutil
import sys

STEPS = {
    "gallery": ["data", "style", "navigation", "saved", "search", "settings", "native"],
}
# The step that adds the native code in `android/`, `ios/` and `web/`.
NATIVE = {"gallery": 7}

name = sys.argv[1]
home = pathlib.Path(__file__).parent / name
steps = home / "steps"
example = pathlib.Path(__file__).parent.parent / "examples" / name
shutil.rmtree(steps, ignore_errors=True)

for number, title in enumerate(STEPS[name], start=1):
    kept, show = [], True
    for line in (home / "app.rs").read_text().splitlines():
        if line.startswith("//#"):
            span = line[3:].strip()
            if not span:
                show = True
            else:
                first, _, last = span.partition("..")
                show = int(first) <= number <= int(last or 99)
        elif show:
            kept.append(line)
    folder = steps / f"{number}-{title}"
    (folder / "src").mkdir(parents=True)
    (folder / "src" / "lib.rs").write_text("\n".join(kept) + "\n")
    if NATIVE.get(name) == number:
        for platform in ("android", "ios", "web"):
            shutil.copytree(example / platform, folder / platform)
if (folder / "src" / "lib.rs").read_text() != (example / "src" / "lib.rs").read_text():
    sys.exit(f"the last step differs from {example}/src/lib.rs: make the same change in both")
print(f"wrote {len(STEPS[name])} steps to {steps}")
