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

# Browsers keep the script for a year, so its address has to change with it.
script = hashlib.sha256((SITE / "tour.js").read_bytes()).hexdigest()[:8]
if f'src="/tour.js?{script}"' not in page:
    problems.append(f"tour.js has changed: write /tour.js?{script} into index.html")

for problem in problems:
    print(f"error: website: {problem}", file=sys.stderr)
sys.exit(1 if problems else print("The website is fine."))
