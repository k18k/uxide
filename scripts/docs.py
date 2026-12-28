"""Makes the documentation readable for programs, after mdBook has made the site.

    mdbook build docs && python3 scripts/docs.py docs/book
    python3 scripts/docs.py        only checks docs/src, without mdBook

Writes llms.txt (https://llmstxt.org), llms-full.txt, every page as Markdown next
to its HTML, sitemap.xml and robots.txt, and puts the version and the buttons
into the pages. All of it comes from docs/src, so it cannot fall behind.
"""

import html
import pathlib
import posixpath
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOURCE = ROOT / "docs/src"
SITE = "https://k18k.github.io/uxide/"

ABOUT = """\
> One Rust codebase for iOS, Android, the web, macOS and Linux, with each platform's own views: UIKit, Android views, the DOM, GTK 4.

Uxide has no virtual DOM and draws nothing itself. A component is a function that runs once; signals update the \
single views they are read in. The macro is `ux!`. It looks like Dioxus and Leptos and works differently, so do not \
write its API from memory: read the pages below, or the [skill for coding agents](https://raw.githubusercontent.com/k18k/uxide/main/skills/uxide/SKILL.md) \
with all that an app needs on one page."""


class Page:
    def __init__(self, title, path, group):
        self.title, self.path, self.group = title, path, group
        self.text = markdown(path)
        self.html = re.sub(r"\.md$", ".html", path)

    def about(self):
        """The first sentence of the page, without links."""
        body = re.sub(r"^# .*\n", "", self.text, count=1).lstrip()
        # A heading, code, a table or a list says nothing by itself.
        if re.match(r"#|```|\||[-*] |<|!\[", body):
            return ""
        first = " ".join(body.split("\n\n")[0].split())
        first = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", first)
        return re.match(r"(.*?[.!?])(?=\s|$)|.*", first)[0].rstrip(":")


def problem(text):
    problems.append(text)


problems = []


def markdown(path):
    """A page as a reader sees it: with its includes, without hidden lines."""
    lines, in_rust, in_code = [], False, False
    for line in (SOURCE / path).read_text().splitlines():
        if found := re.fullmatch(r"\{\{#include (\S+)\}\}", line.strip()):
            lines += (SOURCE / path).parent.joinpath(found[1]).resolve().read_text().rstrip().splitlines()
            continue
        if fence := re.match(r"(\s*)```(\S*)", line):
            in_code = not in_code
            kinds = fence[2].split(",")
            in_rust = in_code and kinds[0] == "rust"
            if in_rust:
                # For the tests only; whether code is wrong is worth knowing.
                line = f"{fence[1]}```" + ",".join(kind for kind in kinds if kind in ("rust", "compile_fail"))
        elif in_rust and re.match(r"\s*#(\s|$)", line):
            continue
        elif in_rust and re.match(r"\s*##", line):
            line = line.replace("##", "#", 1)
        elif "{{#" in line and not in_code:
            problem(f"{path}: do not know `{line.strip()}`")
        lines.append(line)
    # Hidden lines leave empty ones at the edges of a block.
    text = "\n".join(lines).strip() + "\n"
    return re.sub(r"(```rust\S*\n)\n+", r"\1", text)


def pages():
    found, group = [], "Start"
    for line in (SOURCE / "SUMMARY.md").read_text().splitlines():
        if line.startswith("# ") and line != "# Summary":
            group = line[2:].strip()
        elif entry := re.match(r"\s*(?:- )?\[(.+)\]\((.+\.md)\)", line):
            found.append(Page(entry[1], entry[2], group))
    return found


def outside_code(text):
    """The text with its code blanked out."""
    text = re.sub(r"^(\s*)```.*?^\s*```", "", text, flags=re.M | re.S)
    return re.sub(r"(`+)(?!`).+?(?<!`)\1(?!`)", "", text)


def anchors(text):
    """The ids that mdBook gives to the headings."""
    ids = set()
    for heading in re.findall(r"^#+ (.+)$", re.sub(r"^\s*```.*?^\s*```", "", text, flags=re.M | re.S), re.M):
        heading = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading).replace("`", "").strip().lower()
        name = "".join(c if c.isalnum() or c in "-_" else "-" if c.isspace() else "" for c in heading)
        number, unique = 0, name
        while unique in ids:
            number += 1
            unique = f"{name}-{number}"
        ids.add(unique)
    return ids


def check_links(all_pages):
    by_path = {page.path: page for page in all_pages}
    for page in all_pages:
        for target in re.findall(r"\]\(([^)\s]+)\)", outside_code(page.text)):
            if re.match(r"[a-z]+:", target):
                continue
            path, _, anchor = target.partition("#")
            place = posixpath.normpath(posixpath.join(posixpath.dirname(page.path), path)) if path else page.path
            if place in by_path:
                if anchor and anchor not in anchors(by_path[place].text):
                    problem(f"{page.path}: {place} has no heading #{anchor}")
            elif not place.startswith("api/") and not (SOURCE / place).is_file():
                problem(f"{page.path}: there is no {target}")
    known = {SOURCE / path for path in by_path} | {SOURCE / "SUMMARY.md"}
    for file in sorted(SOURCE.rglob("*.md")):
        if file not in known:
            problem(f"{file.relative_to(SOURCE)} is not in SUMMARY.md")


def absolute(page):
    """The page with links that work from anywhere."""

    def fix(link):
        target = link[2]
        if re.match(r"[a-z]+:", target):
            return link[0]
        path, _, anchor = target.partition("#")
        place = posixpath.normpath(posixpath.join(posixpath.dirname(page.path), path)) if path else page.path
        return f"{link[1]}({SITE}{place}{'#' + anchor if anchor else ''})"

    parts = re.split(r"(^\s*```.*?^\s*```)", page.text, flags=re.M | re.S)
    return "".join(part if index % 2 else re.sub(r"(\])\(([^)\s]+)\)", fix, part) for index, part in enumerate(parts))


def version():
    number = re.search(r'^version = "(.+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]
    more = "\n## Unreleased" in (ROOT / "CHANGELOG.md").read_text()
    return number, f"Uxide {number}" + (" and what comes with the next version" if more else "")


def overview(all_pages):
    """llms.txt"""
    text = f"# Uxide\n\n{ABOUT}\n\nThis is about {version()[1]}. All pages in one file: {SITE}llms-full.txt\n"
    groups = {}
    for page in all_pages:
        groups.setdefault("Optional" if page.group == "Contributing" else page.group, []).append(page)
    for name in sorted(groups, key=lambda name: name == "Optional"):
        text += f"\n## {name}\n\n"
        text += "".join(f"- [{page.title}]({SITE}{page.path}): {page.about()}\n" for page in groups[name])
    return text


def everything(all_pages):
    """llms-full.txt"""
    date = subprocess.run(["git", "log", "-1", "--format=%cs"], cwd=ROOT, capture_output=True, text=True).stdout.strip()
    text = f"# The documentation of Uxide\n\n{ABOUT}\n\nThis is about {version()[1]}, of {date}.\n"
    for page in all_pages:
        if page.group != "Contributing":
            text += f"\n---\n\n<!-- {SITE}{page.path} -->\n\n{absolute(page)}"
    return text


def check_files(all_pages, short, full):
    paths = {page.path for page in all_pages}
    links = re.findall(rf"\]\({re.escape(SITE)}([^)]*)\)", short)
    problems.extend(f"llms.txt: there is no {link}" for link in links if link not in paths)
    problems.extend(f"llms.txt misses {page.path}" for page in all_pages if page.path not in links)
    for page in all_pages:
        if page.group != "Contributing" and f"<!-- {SITE}{page.path} -->\n\n# " not in full:
            problem(f"llms-full.txt misses {page.path}, or it does not start with a heading")
        if len(page.about()) < 20:
            problem(f"{page.path}: begin with a sentence that says what the page is for")


def into_html(page, book):
    file = book / page.html
    text = file.read_text()
    up = "../" * page.path.count("/")
    name = posixpath.basename(page.path)
    head = f'    <link rel="alternate" type="text/markdown" href="{name}">\n    </head>'
    tools = f'<p class="page-tools"><button type="button" data-markdown="{name}">Copy as Markdown</button></p>'
    foot = (
        f'<footer class="page-foot">About {html.escape(version()[1])}. '
        f'<a href="{name}">This page as Markdown</a>, for programs also <a href="{up}llms.txt">llms.txt</a> and '
        f'<a href="{up}llms-full.txt">all pages in one file</a>.</footer>'
    )
    for old, new in [("</head>", head), ("<main>", "<main>\n" + tools), ("</main>", foot + "\n</main>")]:
        if text.count(old) != 1:
            problem(f"{page.html}: mdBook has changed, {text.count(old)} times {old}")
        text = text.replace(old, new, 1)
    about = html.escape(page.about().replace("`", ""))
    text = re.sub(r'<meta name="description" content="[^"]*">', lambda _: f'<meta name="description" content="{about}">', text)
    file.write_text(text)


def main():
    all_pages = pages()
    short, full = overview(all_pages), everything(all_pages)
    check_links(all_pages)
    check_files(all_pages, short, full)
    if len(sys.argv) > 1 and not problems:
        book = pathlib.Path(sys.argv[1])
        for page in all_pages:
            (book / page.path).write_text(page.text)
            into_html(page, book)
        (book / "llms.txt").write_text(short)
        (book / "llms-full.txt").write_text(full)
        places = "".join(f"<url><loc>{SITE}{'' if page.html == 'index.html' else page.html}</loc></url>\n" for page in all_pages)
        (book / "sitemap.xml").write_text(
            f'<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n{places}</urlset>\n'
        )
        # Read only at the root of a domain, which this site does not have yet: see
        # docs/src/contributing/architecture.md.
        (book / "robots.txt").write_text(f"User-agent: *\nAllow: /\n\nSitemap: {SITE}sitemap.xml\n")
    if problems:
        sys.exit("\n".join(problems))
    print(f"{len(all_pages)} pages, llms.txt {len(short):,} characters, llms-full.txt {len(full):,}")


main()
