#!/usr/bin/env python3
"""Measures the same app in Uxide and in Expo, on one phone.

    bench/compare/measure.py android [--device <serial>]
    bench/compare/measure.py ios [--device <name or id>] [--team <team id>]

It builds both apps, measures them and writes a table and the raw numbers into
bench/compare/results/. How each number is taken is described in
docs/src/contributing/measurements.md. Needs only Python, Node, and what
`uxide doctor` asks for.
"""

import argparse
import datetime
import json
import os
import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))

import common
from common import APPS, HERE, Load, computer, power, prepare, say, stay_awake, versions

PARTS = ["build", "size", "start", "memory", "scroll", "change"]


def megabytes(value):
    return f"{value / 1e6:.1f} MB"


def spread(entry, unit, digits=0):
    if not entry:
        return None
    middle, low, high = (f"{entry[name]:.{digits}f}" for name in ("median", "min", "max"))
    return f"{middle} {unit} ({low}–{high})"


def middle(values):
    values = sorted(value for value in values if value is not None)
    return values[len(values) // 2] if values else None


def metric(entry, *words):
    """A metric of Xcode, by words in its name."""
    for name, found in (entry or {}).items():
        if all(word in name.lower() for word in words) and found["values"]:
            return f"{middle(found['values']):.1f} {found['unit']}"
    return None


def rows(results):
    """What a number is, and how to write it for one app."""
    is_android = results["platform"] == "android"
    yield "First usable screen", lambda app: spread(app.get("start"), "ms")
    if is_android:
        yield "First frame, may be empty", lambda app: spread(app.get("first_frame"), "ms")
    else:
        yield "The same from the start of the process", lambda app: spread(app.get("start_of_process"), "ms")
    yield "Download, estimated", lambda app: "size" in app and megabytes(app["size"]["download"])
    yield "Installed", lambda app: "installed" in app.get("size", {}) and megabytes(app["size"]["installed"])
    if is_android:

        def memory(name):
            return lambda app: (entry := app.get(f"memory_{name}")) and megabytes(entry["median"])

        yield "Memory after a minute (PSS)", memory("pss")

        def scroll(name, unit):
            return lambda app: "scroll" in app and f"{middle([one[name] for one in app['scroll']])}{unit}"

        yield "Late frames, 1,000 rows", scroll("late_percent", " %")
        yield "Time for a frame, 50th percentile", scroll("p50", " ms")
        yield "Time for a frame, 95th percentile", scroll("p95", " ms")
        yield "Flings to the last row", scroll("flings", "")
    else:
        yield "Memory after a minute", lambda app: middle_of(app.get("memory_metrics"), "absolute")
        yield "Hitches while scrolling 1,000 rows", lambda app: metric(app.get("scroll", {}).get("metrics"), "hitch", "ratio")
        yield "Flings to the last row", lambda app: "scroll" in app and str(app["scroll"]["flings"])
    yield "From saving to seeing, state kept", lambda app: spread(common.summary(app.get("change", {}).get("hot", [])), "s", 1)
    yield "From saving to seeing, app restarted", lambda app: spread(common.summary(app.get("change", {}).get("watch", [])), "s", 1)
    yield "Clean release build", lambda app: spread(app.get("build"), "s")


def middle_of(runs, word):
    values = [number for run in runs or [] for name, one in run.items() if word in name.lower() for number in one["values"]]
    return f"{middle(values) / 1000:.1f} MB" if values else None


def table(results):
    apps = list(results["apps"])
    kind = "" if results["is_real"] else " This is not a phone: do not quote these numbers as if it were one."
    parts = [f"{name} {version}" for name, version in results["versions"].items()]
    lines = [
        f"{results['date']}: {results['device']}.{kind}",
        "",
        f"Built on {results['computer']}, {results['power']}, {results['load']}. {', '.join(parts)}.",
        "",
        f"| | {' | '.join(APPS[app]['name'] for app in apps)} |",
        f"|---|{'---|' * len(apps)}",
    ]
    for title, write in rows(results):
        cells = [write(results["apps"][app]) or "–" for app in apps]
        if any(cell != "–" for cell in cells):
            lines.append(f"| {title} | {' | '.join(cells)} |")
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("platform", choices=["android", "ios", "table"], help="`table` writes the table of a file with raw numbers again")
    parser.add_argument("file", nargs="?", help=argparse.SUPPRESS)
    parser.add_argument("--device", help="the serial of an Android device; the name or id of an iPhone or simulator")
    parser.add_argument("--team", help="your Apple team id, to sign the apps for an iPhone")
    parser.add_argument("--only", default=",".join(PARTS), help=f"some of: {','.join(PARTS)}")
    parser.add_argument("--app", choices=list(APPS), help="only one of the two apps")
    parser.add_argument("--starts", type=int, default=15, help="cold starts of each app")
    parser.add_argument("--rounds", type=int, default=3, help="how often memory and scrolling are measured")
    parser.add_argument("--changes", type=int, default=5, help="how many changes are saved")
    parser.add_argument("--builds", type=int, default=1, help="how many clean builds are timed")
    parser.add_argument("--skip-build", action="store_true", help="measure what the last run has built")
    parser.add_argument("--keep", action="store_true", help="leave the apps on the phone")
    options = parser.parse_args()
    if options.platform == "table":
        print(table(json.loads(pathlib.Path(options.file).read_text())), end="")
        return
    options.only = options.only.split(",")
    if unknown := set(options.only) - set(PARTS):
        parser.error(f"unknown: {', '.join(unknown)}")
    if options.skip_build and "build" in options.only:
        options.only.remove("build")
    options.apps = [options.app] if options.app else list(APPS)

    if options.platform == "android":
        import android as measurements
    else:
        import ios as measurements
    load = Load()
    load.note()
    stay_awake()
    if power() != "on mains power":
        say(f"This computer is {power()}: the times may be longer than on mains power without low power mode.")
    prepare(options.apps)
    command = common.uxide()
    results = {
        "date": datetime.date.today().isoformat(),
        "platform": options.platform,
        "computer": computer(),
        "power": power(),
        "versions": versions(options.apps),
        "options": {name: getattr(options, name) for name in ("only", "starts", "rounds", "changes", "builds")},
        "apps": {},
    }
    measurements.measure(options, command, load, results)
    load.note()
    results["load"], results["load_values"] = load.text(), load.values

    folder = HERE / "results"
    folder.mkdir(exist_ok=True)
    device = re.sub(r"[^a-z0-9]+", "-", results["device"].split(",")[0].lower()).strip("-")
    file = folder / f"{results['date']}-{options.platform}-{device}.json"
    for number in range(2, 100):
        if not file.exists():
            break
        file = folder / f"{results['date']}-{options.platform}-{device}-{number}.json"
    file.write_text(json.dumps(results, indent=1) + "\n")
    file.with_suffix(".md").write_text(table(results))
    print(f"\n{table(results)}")
    say(f"Written to {os.path.relpath(file)} and .md")


if __name__ == "__main__":
    main()
