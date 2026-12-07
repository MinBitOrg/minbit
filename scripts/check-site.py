#!/usr/bin/env python3
"""Check the explainer site in site/ against the repository.

The site's rule is "every factual claim links to the repo file it comes from".
This keeps those links honest when files move, and keeps the page's look and labels in
step with their sources (layer 2 in site/README.md). It fails (exit 1) if:
  - a link to github.com/MinBitOrg/minbit/(blob|tree)/main/<path> names a path that is not in the repo
  - an in-page #anchor has no matching id
  - a local asset (href/src without a scheme, or url() in a stylesheet) is missing
  - an <svg role="img"> has no non-empty <title> and <desc> (the diagram's text alternative)
  - an <img> has no alt attribute
  - colours drift from brand/tokens.json: a colour token in styles.css (dark :root block or the
    prefers-color-scheme: light block) is missing or differs, a colour variable there is not a
    brand token, or a colour literal anywhere in site/ (CSS, JS, HTML attributes) is not a brand
    colour
  - a file in site/assets/logo/ is not byte-identical to the file of the same name in brand/logo/
  - the needs-human:* labels the page names (in its text, and in any link that lists them) are not
    exactly guardrails.escalation_labels in state/workspace.yaml

Usage:
  python3 scripts/check-site.py            run every check
  python3 scripts/check-site.py --cited    print the repo paths the pages link to, one per line
                                           (directories end in "/"), and run no checks
Standard library only.
"""
import argparse
import json
import re
import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlparse

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "site"
REPO_LINK = re.compile(r"^https://github\.com/MinBitOrg/minbit/(?:blob|tree)/main/(.+)$")
LABEL = re.compile(r"needs-human:([a-z0-9]+(?:-[a-z0-9]+)*)")
# A hex colour, not followed by more name characters (so "#bed-rock" or "#faces" do not count) and
# not a URL fragment, an id after a word or an entity ("/#fff", "a#bad", "&#123").
HEX = re.compile(r"(?<![\w/&])#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})(?![\w-])")
FUNC_COLOUR = re.compile(r"\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color)\(", re.IGNORECASE)
# CSS named colours. Checked in CSS values only: in JS strings or HTML they are ordinary words.
NAMED_COLOURS = frozenset("""
aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet
brown burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue
darkcyan darkgoldenrod darkgray darkgreen darkgrey darkkhaki darkmagenta darkolivegreen darkorange
darkorchid darkred darksalmon darkseagreen darkslateblue darkslategray darkslategrey darkturquoise
darkviolet deeppink deepskyblue dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia
gainsboro ghostwhite gold goldenrod gray green greenyellow grey honeydew hotpink indianred indigo ivory
khaki lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan
lightgoldenrodyellow lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen lightskyblue
lightslategray lightslategrey lightsteelblue lightyellow lime limegreen linen magenta maroon
mediumaquamarine mediumblue mediumorchid mediumpurple mediumseagreen mediumslateblue
mediumspringgreen mediumturquoise mediumvioletred midnightblue mintcream mistyrose moccasin
navajowhite navy oldlace olive olivedrab orange orangered orchid palegoldenrod palegreen
paleturquoise palevioletred papayawhip peachpuff peru pink plum powderblue purple rebeccapurple red
rosybrown royalblue saddlebrown salmon sandybrown seagreen seashell sienna silver skyblue slateblue
slategray slategrey snow springgreen steelblue tan teal thistle tomato turquoise violet wheat white
whitesmoke yellow yellowgreen
""".split())
NAMED_COLOUR = re.compile(r"(?<![\w-])(" + "|".join(sorted(NAMED_COLOURS, key=len, reverse=True)) + r")(?![\w-])",
                          re.IGNORECASE)
# CSS declaration values (after "prop:", up to ";" or "}"), so "#abc {" selectors are not read as colours.
CSS_DECL_VALUE = re.compile(r":(?!:)\s*([^;{}]+)(?=[;}])")
JS_COMMENT = re.compile(r"/\*.*?\*/|(?<![:\\\w\"'])//[^\n]*", re.DOTALL)
# Attributes whose values are references or names, never colours.
NON_COLOUR_ATTRS = {"id", "class", "for", "name", "rel", "type", "action", "alt", "title"}


class Page(HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self.ids: set[str] = set()
        self.links: list[str] = []
        self.problems: list[str] = []
        self.text: list[str] = []
        self.colour_values: list[tuple[int, str]] = []  # (line, attribute value or <style> text)
        self._svg: dict | None = None
        self._in: str | None = None  # "title" or "desc" while inside one, in an svg
        self._tag: str | None = None

    def handle_starttag(self, tag, attrs):
        self._tag = tag
        a = dict(attrs)
        if a.get("id"):
            self.ids.add(a["id"])
        for key in ("href", "src"):
            if a.get(key):
                self.links.append(a[key])
        for key, value in attrs:
            if value and not (
                key in NON_COLOUR_ATTRS
                or key.endswith("href")
                or key.endswith("src")
                or key.startswith("aria-")
            ):
                self.colour_values.append((self.getpos()[0], value))
        if tag == "img" and "alt" not in a:
            self.problems.append(f"<img src={a.get('src')!r}> has no alt text")
        if tag == "svg" and a.get("role") == "img":
            self._svg = {"line": self.getpos()[0], "title": "", "desc": ""}
        if self._svg is not None and tag in ("title", "desc"):
            self._in = tag

    def handle_data(self, data):
        if self._tag == "style":
            self.colour_values.append((self.getpos()[0], css_values(data)))
        elif self._tag == "script":
            self.colour_values.append((self.getpos()[0], JS_COMMENT.sub("", data)))
        else:
            self.text.append(data)
        if self._svg is not None and self._in:
            self._svg[self._in] += data

    def handle_endtag(self, tag):
        self._tag = None
        if tag in ("title", "desc"):
            self._in = None
        if tag == "svg" and self._svg is not None:
            for part in ("title", "desc"):
                if not self._svg[part].strip():
                    self.problems.append(f"svg at line {self._svg['line']} has no <{part}> text")
            self._svg = None


def parse(page_path: Path) -> Page:
    page = Page()
    page.feed(page_path.read_text(encoding="utf-8"))
    return page


def repo_path(link: str) -> str | None:
    """The repo-relative path a github.com/MinBitOrg/minbit/... link names, or None."""
    m = REPO_LINK.match(link)
    return unquote(m.group(1).split("#")[0].split("?")[0]) if m else None


def check(page_path: Path, page: Page) -> list[str]:
    problems = list(page.problems)
    for link in page.links:
        rel = repo_path(link)
        if rel is not None:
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


# ---------------------------------------------------------------- colours

DARK_ROOT = re.compile(r"(?<![\w-]):root\s*\{([^}]*)\}")
LIGHT_ROOT = re.compile(
    r"@media\s*\(\s*prefers-color-scheme\s*:\s*light\s*\)\s*\{\s*:root\s*\{([^}]*)\}"
)
# A custom property; the last one in a block may omit its ";".
CSS_VAR = re.compile(r"--([\w-]+)\s*:\s*([^;{}]+?)\s*(?:;|(?=\})|$)")
CSS_COMMENT = re.compile(r"/\*.*?\*/", re.DOTALL)


def brand_colours(tokens_path: Path) -> dict[str, dict[str, str]]:
    """{theme: {token name: lower-case value}} from the design system's tokens.json."""
    tokens = json.loads(tokens_path.read_text(encoding="utf-8"))
    themes: dict[str, dict[str, str]] = {"dark": {}, "light": {}}
    for token in tokens["color"]["tokens"]:
        for theme, value in token["value"].items():
            themes.setdefault(theme, {})[token["name"]] = value.strip().lower()
    return themes


def css_values(css: str) -> str:
    """Only the declaration values of a stylesheet (comments and selectors dropped)."""
    css = CSS_COMMENT.sub("", css)
    return "\n".join(m.group(1) for m in CSS_DECL_VALUE.finditer(css))


def is_colour(value: str) -> bool:
    v = value.strip()
    return bool(HEX.fullmatch(v) or FUNC_COLOUR.match(v) or v.lower() in NAMED_COLOURS)


def css_colour_literals(values: str) -> list[str]:
    """colour_literals plus named colours, for CSS declaration values (from css_values)."""
    return colour_literals(values) + [m.group(0) for m in NAMED_COLOUR.finditer(values)]


def colour_literals(text: str) -> list[str]:
    """Hex colours and colour functions such as rgb( in a piece of CSS, JS or an attribute."""
    return [m.group(0) for m in HEX.finditer(text)] + [
        m.group(0) + "…)" for m in FUNC_COLOUR.finditer(text)
    ]


def check_colours(css_path: Path, tokens_path: Path, pages: dict[Path, Page]) -> list[str]:
    brand = brand_colours(tokens_path)
    allowed = {v for theme in brand.values() for v in theme.values()}
    css = CSS_COMMENT.sub(lambda m: "\n" * m.group(0).count("\n"), css_path.read_text(encoding="utf-8"))
    name = css_path.relative_to(ROOT)
    tokens_name = tokens_path.relative_to(ROOT)
    problems = []

    light = LIGHT_ROOT.search(css)
    dark = next((m for m in DARK_ROOT.finditer(css) if not light or m.start() < light.start()
                 or m.start() > light.end()), None)
    blocks = {"dark": dark, "light": light}
    for theme, block in blocks.items():
        if block is None:
            problems.append(f"{name}: no {theme} :root block with the colour tokens")
            continue
        declared = {k: v.strip().lower() for k, v in CSS_VAR.findall(block.group(1))}
        for token, value in brand.get(theme, {}).items():
            if token not in declared:
                problems.append(f"{name}: {theme} theme is missing --{token} ({value} in {tokens_name})")
            elif declared[token] != value:
                problems.append(
                    f"{name}: {theme} --{token} is {declared[token]}, {tokens_name} says {value}"
                )
        for var, value in declared.items():
            if var not in brand.get(theme, {}) and is_colour(value):
                problems.append(f"{name}: {theme} --{var}: {value} is not a colour token in {tokens_name}")

    # Every other colour value (outside the token declarations checked above, including plain
    # declarations inside the :root blocks) must be a brand colour.
    spans = [(b.start(1) + m.start(), b.start(1) + m.end())
             for b in blocks.values() if b for m in CSS_VAR.finditer(b.group(1))]
    rest = css
    for start, end in sorted(spans, reverse=True):
        rest = rest[:start] + rest[end:]
    # A brand token redefined outside its checked block (a later :root, a selector) would override
    # the checked value.
    for m in CSS_VAR.finditer(rest):
        if any(m.group(1) in theme for theme in brand.values()):
            line = rest.count("\n", 0, m.start()) + 1
            problems.append(f"{name} line {line}: --{m.group(1)} is redefined outside the two token blocks")
    found = [(name, lit) for lit in css_colour_literals(css_values(rest))]
    for other in sorted(SITE.rglob("*.css")):
        if other != css_path:
            text = css_values(other.read_text(encoding="utf-8"))
            found += [(other.relative_to(ROOT), lit) for lit in css_colour_literals(text)]
    for js in sorted(SITE.rglob("*.js")):
        text = JS_COMMENT.sub("", js.read_text(encoding="utf-8"))
        found += [(js.relative_to(ROOT), lit) for lit in colour_literals(text)]
    for page_path, page in pages.items():
        for line, value in page.colour_values:
            found += [(f"{page_path.relative_to(ROOT)} line {line}", lit) for lit in colour_literals(value)]
    for where, lit in found:
        if lit.lower() not in allowed:
            problems.append(f"{where}: colour {lit} is not a brand colour (use a token from {tokens_name})")
    return problems


# ---------------------------------------------------------------- logos

def check_logos(site_logo: Path, brand_logo: Path) -> list[str]:
    """Every logo the site ships is a byte-identical copy of the brand file with the same name."""
    problems = []
    for f in sorted(p for p in site_logo.glob("*") if p.is_file()):
        source = brand_logo / f.name
        where = f.relative_to(ROOT)
        if not source.is_file():
            problems.append(f"{where}: no file of that name in {brand_logo.relative_to(ROOT)}/")
        elif f.read_bytes() != source.read_bytes():
            problems.append(f"{where}: differs from {source.relative_to(ROOT)} (copy it, never edit it)")
    return problems


# ---------------------------------------------------------------- labels

def escalation_labels(workspace_path: Path) -> list[str]:
    """guardrails.escalation_labels from workspace.yaml (a block list; read without a YAML library)."""
    labels: list[str] = []
    key_indent: int | None = None
    for raw in workspace_path.read_text(encoding="utf-8").splitlines():
        line = raw.split(" #")[0].rstrip()
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        indent = len(line) - len(line.lstrip())
        if key_indent is None:
            if line.strip() == "escalation_labels:":
                key_indent = indent
            continue
        item = line.strip()
        if item.startswith("- ") and indent >= key_indent:
            labels.append(item[2:].strip().strip("'\""))
        else:
            break
    return labels


def check_labels(workspace_path: Path, pages: dict[Path, Page]) -> list[str]:
    expected = escalation_labels(workspace_path)
    ws = workspace_path.relative_to(ROOT)
    if not expected:
        return [f"{ws}: no guardrails.escalation_labels found"]
    want = {label.removeprefix("needs-human:") for label in expected}
    problems = []

    def compare(where: str, named: set[str]) -> None:
        if missing := sorted(want - named):
            problems.append(f"{where} does not name: " + ", ".join(f"needs-human:{m}" for m in missing))
        if extra := sorted(named - want):
            problems.append(
                f"{where} names labels not in {ws}: " + ", ".join(f"needs-human:{e}" for e in extra)
            )

    # The page text must name every label, even if it names none (the table was removed).
    compare("site/ page text", {l for page in pages.values() for l in LABEL.findall(" ".join(page.text))})
    for page_path, page in pages.items():
        name = page_path.relative_to(ROOT)
        for link in page.links:
            in_link = set(LABEL.findall(unquote(link)))
            if len(in_link) > 1:  # a link that lists the labels (a PR search) must list all of them
                compare(f"{name}: the link {link[:60]}…", in_link)
    return problems


# ---------------------------------------------------------------- main

def cited(pages: dict[Path, Page]) -> list[str]:
    """Repo paths the pages link to; directories end in "/"."""
    paths = set()
    for page in pages.values():
        for link in page.links:
            rel = repo_path(link)
            if rel:
                rel = rel.rstrip("/")
                paths.add(rel + "/" if (ROOT / rel).is_dir() else rel)
    return sorted(paths)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Check the explainer site in site/ against the repo.")
    parser.add_argument("--cited", action="store_true",
                        help="print the repo paths the pages link to and run no checks")
    args = parser.parse_args(argv)

    page_paths = sorted(SITE.glob("*.html"))
    if not page_paths:
        print("no pages found in site/", file=sys.stderr)
        return 1
    pages = {p: parse(p) for p in page_paths}
    if args.cited:
        for path in cited(pages):
            print(path)
        return 0

    problems = [p for path, page in pages.items() for p in check(path, page)]
    for css in sorted(SITE.glob("*.css")):
        problems += check_css(css)
    problems += check_colours(SITE / "styles.css", ROOT / "brand" / "tokens.json", pages)
    problems += check_logos(SITE / "assets" / "logo", ROOT / "brand" / "logo")
    problems += check_labels(ROOT / "state" / "workspace.yaml", pages)
    for p in problems:
        print(f"✗ {p}", file=sys.stderr)
    if not problems:
        print(f"site OK ({len(pages)} page(s); links, colours, logos and labels match the repo)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
