#!/usr/bin/env python3
"""Makes docs/src/reference/support.md of docs/support.toml, and compares it with the code.

    python3 scripts/support.py           writes the page
    python3 scripts/support.py --check   fails if the page is not up to date

Both fail when an element or a module has no row, or a cell says something else than the
`#[native_module]` of the module. What only a person knows, such as what was tried on a
phone, no script can find: see the rules in AGENTS.md.
"""

import pathlib
import re
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
PAGE = ROOT / "docs/src/reference/support.md"
TARGETS = {"ios": "iOS", "android": "Android", "web": "Web", "gtk": "Linux", "windows": "Windows", "mac": "macOS"}
# From the best to the worst.
STATES = {
    "yes": "✓ Yes",
    "partly": "◐ Partly",
    "planned": "… Planned",
    "no": "– Not planned",
    "impossible": "✕ Impossible",
}
TRIED = {"device": "device", "sim": None, "tests": "tests", "never": "not tried"}
PLACES = {"ios": "simulator", "android": "emulator", "web": "browser", "gtk": "browser", "windows": "browser", "mac": "browser"}
ISSUES = "https://github.com/k18k/uxide/issues/"

HEAD = """\
# What works where

This page says for every element, module and command of Uxide on which platforms it works, how well that was tried, and whether a gap will ever close.

**Is it there?**

<div class="uxide-support">

| | |
|---|---|
| ✓ Yes | It works |
| ◐ Partly | It works with a limit, which stands below the table |
| … Planned | Not there yet, and there is an issue for it |
| – Not planned | It would be possible, but nobody intends to do it. Help is welcome |
| ✕ Impossible | The platform has nothing for it, and that will not change |

</div>

**How was it tried?** The word after it says so, and the strongest color is a real device:

<div class="uxide-support">

| | |
|---|---|
| device | On a real phone or computer, by a person |
| simulator, emulator, browser | In the simulator of Apple, the emulator of Google, or a browser without a window, mostly Chromium |
| tests | By automatic tests and in pictures of apps that nobody has used: for Linux on a virtual screen, for macOS in an invisible window on a real Mac, for Windows in a window of Windows 11 |
| not tried | It compiles, and nobody has written down that it worked |

</div>

Two apps built with Uxide have been used on an iPhone 11, and one of them on a phone with Android too. The rows that they cannot do without say `device`, with the version and the day in the notes. **Nobody has gone through the whole list on a phone.** If you have a few minutes: the app [Kitchen sink](https://github.com/k18k/uxide/tree/main/examples/kitchen-sink) has a card for each row, also [in a browser](https://kitchen-sink.uxide.dev/), and makes a report to [paste here](https://github.com/k18k/uxide/issues/156).

macOS and Linux are there since 0.5, and [Windows](../guide/windows.md) since 0.8, whatever the last column says. A row with ↳ is one ability of the feature above it, and the feature shows the worst of its abilities. The compiler knows most of this too: it refuses a module on a platform without it, until you say [what takes its place](../guide/targets.md).
"""

problems = []


def problem(text):
    problems.append(text)


def code_of_elements():
    """The headings of the quick reference, which a test of the framework compares with the code."""
    text = (ROOT / "docs/src/reference/quick.md").read_text()
    part = text.split("## Elements and properties")[1].split("\n## ")[0]
    names = [name.strip() for line in re.findall(r"^### (.+)$", part, re.M) for name in line.split(",")]
    return {name for name in names if name != "Every visible element"}


def code_of_modules():
    """The folders of the modules, and the targets of each trait with native code in them."""
    folders, traits = set(), {}
    for folder in sorted(path for path in (ROOT / "modules").iterdir() if path.is_dir()):
        folders.add(folder.name)
        for file in sorted(folder.glob("*.rs")):
            for given, name in re.findall(r"#\[native_module\(([^)]*)\)\]\s*(?:pub(?:\([^)]*\))? )?trait (\w+)", file.read_text()):
                traits[f"{folder.name}/{name}"] = {part.split("=")[0].strip() for part in given.split(",")} & set(TARGETS)
    return folders, traits


def cells(row, usual):
    found = {}
    for target in TARGETS:
        state, _, tried = row.get(target, usual[target]).partition(" ")
        if state not in STATES or (tried not in TRIED if state in ("yes", "partly") else tried):
            problem(f"{title(row)}: do not know `{row.get(target)}`")
            state, tried = "yes", "tests"
        found[target] = (state, tried)
    return found


def title(row):
    return row.get("name") or ", ".join(f"`{name}`" for name in row["elements"])


def worst(own, parts):
    """The state of a feature with abilities: that of the worst one, but no worse than "partly"."""
    result = {}
    for target, (state, tried) in own.items():
        if state == "yes" and any(part[target][0] != "yes" for part in parts):
            state = "partly"
        result[target] = (state, tried)
    return result


def show(target, cell):
    state, tried = cell
    if state not in ("yes", "partly"):
        return STATES[state]
    return f"{STATES[state]}, {TRIED[tried] or PLACES[target]}"


def linked(note):
    return re.sub(r"(?<![\w/\[])#(\d+)", rf"[#\1]({ISSUES}\1)", note)


def check_against_code(row, found, traits):
    for name in row.get("traits", []):
        if name not in traits:
            problem(f"{title(row)}: there is no native module {name}")
            continue
        for target, (state, _) in found.items():
            # Some native halves only answer that there is nothing: `stubs` in the table.
            is_there = target in traits[name] and target not in row.get("stubs", [])
            if is_there and state not in ("yes", "partly"):
                problem(f"{title(row)}: {name} has native code for {TARGETS[target]}, and the table says {state}")
            if target not in traits[name] and state == "yes" and name != "media/SmallWindow":
                problem(f"{title(row)}: {name} has no native code for {TARGETS[target]}, and the table says yes")


def check_notes(row, found):
    notes = row.get("notes", {})
    for target, (state, _) in found.items():
        if state != "yes" and target not in notes:
            problem(f"{title(row)}: say in `notes` why {TARGETS[target]} is not a yes")
        if state == "planned" and "#" not in notes.get(target, ""):
            problem(f"{title(row)}: name the issue for {TARGETS[target]}")
        if _ == "device" and not re.search(r"\d+\.\d+", notes.get(target, "")):
            problem(f"{title(row)}: say in `notes` with which version and when it ran on a device")
    for target in notes:
        if target not in TARGETS:
            problem(f"{title(row)}: do not know the target `{target}`")


def page(data, traits):
    text = [HEAD]
    for group in data["group"]:
        text.append(f"## {group['name']}\n")
        # For the style sheet: eight columns need all the space there is.
        text.append('<div class="uxide-support">\n')
        text.append("| | " + " | ".join(TARGETS.values()) + " | Since |")
        text.append("|---" * (len(TARGETS) + 2) + "|")
        notes = []
        for row in group["row"]:
            own = cells(row, data["usual"])
            parts = [(part, cells(part, data["usual"])) for part in row.get("parts", [])]
            # What is not there has no abilities either.
            for _, found in parts:
                for target in found:
                    if own[target][0] not in ("yes", "partly"):
                        found[target] = own[target]
            name = f"[{title(row)}]({row['docs']})" if "docs" in row else title(row)
            lines = [(row, name, worst(own, [found for _, found in parts]), own)]
            lines += [(part, f"↳ {part['name']}", found, found) for part, found in parts]
            for entry, name, shown, found in lines:
                check_against_code(entry, found, traits)
                check_notes(entry, {t: c for t, c in found.items() if entry is row or own[t][0] in ("yes", "partly")})
                text.append(f"| {name} | " + " | ".join(show(target, shown[target]) for target in TARGETS) + f" | {entry['since']} |")
                for target in TARGETS:
                    if note := entry.get("notes", {}).get(target):
                        notes.append(f"- **{title(entry)}**, {TARGETS[target]}: {linked(note)}")
        text.append("\n</div>")
        if notes:
            text.append("\n### Notes on " + group["name"].lower() + "\n")
            text += notes
        text.append("")
    text.append("<!-- Made by scripts/support.py from docs/support.toml. Change that file, not this one. -->")
    return "\n".join(text).rstrip() + "\n"


def main():
    data = tomllib.loads((ROOT / "docs/support.toml").read_text())
    folders, traits = code_of_modules()
    rows = [entry for group in data["group"] for row in group["row"] for entry in (row, *row.get("parts", []))]
    elements = {name for row in rows for name in row.get("elements", [])}
    for name in sorted(code_of_elements() ^ elements):
        problem(f"`{name}` is an element without a row" if name not in elements else f"`{name}` is not an element")
    named = {row["module"] for row in rows if "module" in row}
    for name in sorted(folders ^ named):
        problem(f"modules/{name} has no row" if name in folders else f"there is no modules/{name}")
    for name in sorted(set(traits) - {name for row in rows for name in row.get("traits", [])}):
        problem(f"the native module {name} has no row")
    made = page(data, traits)
    if "--check" not in sys.argv:
        PAGE.write_text(made)
    elif not PAGE.is_file() or PAGE.read_text() != made:
        problem("the page is not up to date: run python3 scripts/support.py")
    for text in problems:
        print(f"docs/support.toml: {text}", file=sys.stderr)
    if problems:
        sys.exit(1)
    print(f"{len(rows)} rows in the table of support")


main()
