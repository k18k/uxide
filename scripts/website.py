#!/usr/bin/env python3
"""Checks uxide.dev, the files in website/: what search engines read says the same as the page, the version is the
released one, and every file that it names is there. CI runs it."""

import hashlib
import html
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "website"
page = (SITE / "index.html").read_text()
problems = []


def text(markup):
    return " ".join(html.unescape(re.sub(r"<[^>]+>", "", markup)).split())


def one(pattern):
    found = re.findall(pattern, page, re.S)
    if len(found) != 1:
        problems.append(f"index.html has {len(found)} times {pattern}")
    return html.unescape(found[0]) if found else ""


title, description = one(r"<title>(.*?)</title>"), one(r'<meta name="description" content="(.*?)">')
if not 30 <= len(title) <= 60:
    problems.append(f"the title has {len(title)} characters, and a search shows about 60")
if not 70 <= len(description) <= 160:
    problems.append(f"the description has {len(description)} characters, and a search shows about 160")
if len(re.findall(r"<h1[ >]", page)) != 1:
    problems.append("the page needs one h1")

data = json.loads(one(r'<script type="application/ld\+json">(.*?)</script>'))
asked = next(part for part in data["@graph"] if part["@type"] == "FAQPage")["mainEntity"]
said = {question["name"]: question["acceptedAnswer"]["text"] for question in asked}
shown = re.findall(r"<summary><h3>(.*?)</h3></summary>\s*<p>(.*?)</p>", page, re.S)
if [text(question) for question, _ in shown] != list(said):
    problems.append("the questions differ from those in the data for search engines")
for question, answer in shown:
    # A link for more may follow the answer.
    if not text(answer).startswith(said.get(text(question), "-")):
        problems.append(f"the answer differs from the data for search engines: {text(question)}")

released = re.search(r"^## (\d+\.\d+)\.\d+ \(", (ROOT / "CHANGELOG.md").read_text(), re.M)[1]
for name in ("index.html", "llms.txt"):
    for version in set(re.findall(r"[Vv]ersion (\d+\.\d+)\b", (SITE / name).read_text())):
        # 1.0 is the one that is to come, and 2.0 the one of the Apache License.
        if version not in (released, "1.0", "2.0"):
            problems.append(f"{name} says version {version}, and the released one is {released}")

styles = "".join(re.findall(r"<style[^>]*>(.*?)</style>", page, re.S))
moves = set(re.findall(r"@keyframes ([\w-]+)", styles))
for value in re.findall(r"animation:([^;}!]+)", styles):
    for name in re.findall(r"(?:^|,)\s*([a-z][\w-]*)", re.sub(r"\([^)]*\)", "", value)):
        if name != "none" and name not in moves:
            problems.append(f"index.html moves something with `{name}`, and has no @keyframes of that name")

ids = set(re.findall(r'\bid="([^"]+)"', page))
for file in ("index.html", "404.html"):
    for link in re.findall(r'(?:href="(?=#)|(?:href|src|content)="(?=/|https://uxide\.dev/))([^"]+)"', (SITE / file).read_text()):
        path = link.removeprefix("https://uxide.dev").lstrip("/").split("?")[0]
        if path.startswith("#"):
            if path[1:] not in ids:
                problems.append(f"{file} leads to {link}, which is not there")
        elif path and not (SITE / path).is_file():
            problems.append(f"{file} names {link}, which is not there")
for font in re.findall(r"url\(/([^)]+)\)", page):
    if not (SITE / font).is_file():
        problems.append(f"index.html names {font}, which is not there")

# The code of the tour is that of demo-live, which compiles and of which the pictures are. Only what
# rustfmt decides may differ: where lines break, and braces around one expression. What a step leaves out, or puts into another file, begins with a line `// …`.
LIVE = ROOT / "demo-live"
NATIVE = {3: "src/steps/s02.rs", 22: "src/steps/s25.rs", 23: "ios/Speech.swift", 24: "android/modules/Speech.kt", 6: "src/steps/s04.rs"}


def bare(code):
    return re.sub(r"\s+|\bpub\b|[{},]", "", code)


def compare(name, code, files):
    there = bare("".join(file.read_text() for file in files if file.is_file()))
    for part in re.split(r"^\s*// .*$|\n\s*\n|(?<=;)\n(?=use )", html.unescape(re.sub(r"<[^>]+>", "", code)), flags=re.M):
        if bare(part) not in there:
            problems.append(f"{name} has code that demo-live does not have: {' '.join(part.split())[:90]}")


steps = re.findall(r'<article class="step"((?:\s[\w-]+(?:="[^"]*")?)*)>(.*?)</article>', page, re.S)
if len(steps) != page.count('<article class="step"'):
    problems.append("a step of the tour has settings that this check does not read")
for number, (settings, step) in enumerate(steps, 1):
    code = re.search(r'<pre class="code"[^>]*>(.*?)</pre>', step, re.S)
    if code and "uxide.toml" not in settings:
        own = LIVE / NATIVE.get(number, f"src/steps/s{number:02}.rs")
        kept = re.sub(r"<del>.*?</del>", "", code[1], flags=re.S)
        compare(f"step {number}", kept, [own, *sorted(own.with_suffix("").glob("**/*.rs"))])
    hot = re.search(r'data-hot="([^"]+)"', settings)
    film = re.search(r'data-film="([^"]+)"', settings)
    only = re.search(r'data-on="([^"]+)"', settings)
    for system in ([only[1]] if only else ["ios", "android"]) if film else []:
        for end in (".mp4", "-first.webp", "-last.webp", *(["-hot.mp4", "-hot-last.webp"] if hot else [])):
            if not (SITE / f"shots/{system}/{film[1]}{end}").is_file():
                problems.append(f"step {number} shows shots/{system}/{film[1]}{end}, which is not there")

# Browsers keep the films for a year too: demo-live/cut.py writes their mark.
mark = hashlib.sha256(b"".join(file.read_bytes() for file in sorted((SITE / "shots").glob("*/*.*")))).hexdigest()[:8]
if f'data-shots="{mark}"' not in page:
    problems.append(f'the films have changed: write data-shots="{mark}" into index.html')
hero = one(r'<pre class="hcode"[^>]*>(.*?)</pre>')
compare("the counter", hero.replace("&", "&amp;"), [LIVE / "src/steps/counter.rs"])

# Browsers keep the script for a year, so its address has to change with it.
script = hashlib.sha256((SITE / "tour.js").read_bytes()).hexdigest()[:8]
if f'src="/tour.js?{script}"' not in page:
    problems.append(f"tour.js has changed: write /tour.js?{script} into index.html")

for problem in problems:
    print(f"error: website: {problem}", file=sys.stderr)
sys.exit(1 if problems else print("The website is fine."))
