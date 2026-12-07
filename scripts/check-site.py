#!/usr/bin/env python3
"""Check the explainer site in site/ against the repository.

The site's rule is "every factual claim links to the repo file it comes from".
This keeps those links honest when files move. It fails (exit 1) if:
  - a link to github.com/MinBitOrg/minbit/(blob|tree)/main/<path> names a path that is not in the repo
  - an in-page #anchor has no matching id
  - a local asset (href/src without a scheme, or url() in a stylesheet) is missing
  - an <svg role="img"> has no non-empty <title> and <desc> (the diagram's text alternative)
  - an <img> has no alt attribute

Usage: python3 scripts/check-site.py     (standard library only)
"""
import re
import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlparse

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "site"
REPO_LINK = re.compile(r"^https://github\.com/MinBitOrg/minbit/(?:blob|tree)/main/(.+)$")


class Page(HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self.ids: set[str] = set()
        self.links: list[str] = []
        self.problems: list[str] = []
        self._svg: dict | None = None
        self._in: str | None = None  # "title" or "desc" while inside one, in an svg

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if a.get("id"):
            self.ids.add(a["id"])
        for key in ("href", "src"):
            if a.get(key):
                self.links.append(a[key])
        if tag == "img" and "alt" not in a:
            self.problems.append(f"<img src={a.get('src')!r}> has no alt text")
        if tag == "svg" and a.get("role") == "img":
            self._svg = {"line": self.getpos()[0], "title": "", "desc": ""}
        if self._svg is not None and tag in ("title", "desc"):
            self._in = tag

    def handle_data(self, data):
        if self._svg is not None and self._in:
            self._svg[self._in] += data

    def handle_endtag(self, tag):
        if tag in ("title", "desc"):
            self._in = None
        if tag == "svg" and self._svg is not None:
            for part in ("title", "desc"):
                if not self._svg[part].strip():
                    self.problems.append(f"svg at line {self._svg['line']} has no <{part}> text")
            self._svg = None


def check(page_path: Path) -> list[str]:
    page = Page()
    page.feed(page_path.read_text(encoding="utf-8"))
    problems = list(page.problems)
    for link in page.links:
        m = REPO_LINK.match(link)
        if m:
            rel = unquote(m.group(1).split("#")[0].split("?")[0])
            if not (ROOT / rel).exists():
                problems.append(f"repo link points at a missing path: {rel}")
        elif link.startswith("#"):
            if link[1:] and link[1:] not in page.ids:
                problems.append(f"anchor {link} has no matching id")
        elif not urlparse(link).scheme and not link.startswith("//"):
            if not (page_path.parent / unquote(link.split("#")[0].split("?")[0])).exists():
                problems.append(f"local file missing: {link}")
    return [f"{page_path.relative_to(ROOT)}: {p}" for p in problems]


CSS_URL = re.compile(r"""url\(\s*["']?([^"')]+)["']?\s*\)""")


def check_css(css_path: Path) -> list[str]:
    """Fonts and images referenced from a stylesheet must exist next to it."""
    problems = []
    for ref in CSS_URL.findall(css_path.read_text(encoding="utf-8")):
        if not urlparse(ref).scheme and not (css_path.parent / unquote(ref.split("#")[0])).exists():
            problems.append(f"{css_path.relative_to(ROOT)}: local file missing: {ref}")
    return problems


def main() -> int:
    pages = sorted(SITE.glob("*.html"))
    if not pages:
        print("no pages found in site/", file=sys.stderr)
        return 1
    problems = [p for page in pages for p in check(page)]
    for css in sorted(SITE.glob("*.css")):
        problems += check_css(css)
    for p in problems:
        print(f"✗ {p}", file=sys.stderr)
    if not problems:
        print(f"site OK ({len(pages)} page(s))")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
