"""Tests for check-site.py's drift checks. Run: python3 -m unittest discover -s scripts -p 'test_*.py'"""
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location("check_site", Path(__file__).with_name("check-site.py"))
cs = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(cs)

TOKENS = {"color": {"tokens": [
    {"name": "bg", "value": {"dark": "#0b0f0e", "light": "#f6f7f4"}},
    {"name": "bit", "value": {"dark": "#3fe08a", "light": "#0a7a43"}},
]}}
CSS = """/* a comment with #123456 is ignored */
:root {
  --bg: #0b0f0e;
  --bit: #3fe08a;
  --rail: 184px;
}
@media (prefers-color-scheme: light) {
  :root {
    --bg: #F6F7F4;
    --bit: #0a7a43;
  }
}
body { background: var(--bg); }
"""
PAGE = """<!doctype html><html><head><meta name="theme-color" content="#0b0f0e"></head><body>
<a href="#top" id="top">top</a>
<a href="https://github.com/MinBitOrg/minbit/tree/main/docs/">docs</a>
<a href="https://github.com/MinBitOrg/minbit/blob/main/docs/a.md#x">a</a>
<p>needs-human:security and needs-human:release</p>
<a href="https://github.com/MinBitOrg/minbit/pulls?q=label%3A%22needs-human%3Asecurity%22%2C%22needs-human%3Arelease%22">open</a>
<svg><rect fill="#3fe08a"/></svg>
</body></html>"""
WORKSPACE = """guardrails:
  auto_merge: true
  escalation_labels:
  - needs-human:security
  - 'needs-human:release'
other: 1
"""


class DriftChecks(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        self.root, self.site = root, root / "site"
        (self.site / "assets" / "logo").mkdir(parents=True)
        (root / "brand" / "logo").mkdir(parents=True)
        (root / "state").mkdir()
        (root / "docs").mkdir()
        (root / "docs" / "a.md").write_text("a")
        (root / "brand" / "tokens.json").write_text(json.dumps(TOKENS))
        (self.site / "styles.css").write_text(CSS)
        (self.site / "index.html").write_text(PAGE)
        (self.site / "main.js").write_text("var x = 1;\n")
        (root / "state" / "workspace.yaml").write_text(WORKSPACE)
        for name in ("mark.svg", "favicon.svg"):
            (root / "brand" / "logo" / name).write_bytes(b"<svg/>" + name.encode())
            (self.site / "assets" / "logo" / name).write_bytes(b"<svg/>" + name.encode())
        self._saved = cs.ROOT, cs.SITE
        cs.ROOT, cs.SITE = root, self.site

    def tearDown(self):
        cs.ROOT, cs.SITE = self._saved
        self.tmp.cleanup()

    def pages(self):
        return {p: cs.parse(p) for p in sorted(self.site.glob("*.html"))}

    def colours(self):
        return cs.check_colours(self.site / "styles.css", self.root / "brand" / "tokens.json", self.pages())

    def labels(self):
        return cs.check_labels(self.root / "state" / "workspace.yaml", self.pages())

    def logos(self):
        return cs.check_logos(self.site / "assets" / "logo", self.root / "brand" / "logo")

    def test_clean_site_passes(self):
        self.assertEqual(self.colours(), [])
        self.assertEqual(self.labels(), [])
        self.assertEqual(self.logos(), [])
        self.assertEqual(cs.main([]), 0)

    def test_token_value_drift(self):
        (self.site / "styles.css").write_text(CSS.replace("--bit: #0a7a43", "--bit: #0a7a44"))
        [p] = self.colours()
        self.assertIn("light --bit is #0a7a44", p)

    def test_missing_token_and_extra_colour_var(self):
        (self.site / "styles.css").write_text(CSS.replace("  --bit: #3fe08a;\n", "  --pink: #ff00ff;\n"))
        problems = self.colours()
        self.assertTrue(any("dark theme is missing --bit" in p for p in problems), problems)
        self.assertTrue(any("--pink: #ff00ff is not a colour token" in p for p in problems), problems)

    def test_literals_outside_tokens(self):
        (self.site / "styles.css").write_text(CSS + "a { color: #3fe08a; border-color: rgb(1, 2, 3); }\n")
        (self.site / "main.js").write_text('el.style.fill = "#abcdef"; location.hash = "#faces";\n')
        (self.site / "index.html").write_text(PAGE.replace('fill="#3fe08a"', 'fill="#123"'))
        problems = self.colours()
        self.assertEqual(len(problems), 3, problems)
        self.assertTrue(any("rgb(" in p for p in problems))
        self.assertTrue(any("main.js: colour #abcdef" in p for p in problems))
        self.assertTrue(any("colour #123 " in p for p in problems))

    def test_selectors_and_comments_are_not_colours(self):
        (self.site / "styles.css").write_text(CSS + "#bad, a:not(#ace):hover { color: var(--bit); }\n")
        (self.site / "main.js").write_text('// was #abcdef\n/* #123456 */ var u = "https://x/#fff";\n')
        self.assertEqual(self.colours(), [])

    def test_plain_declaration_in_root_block(self):
        (self.site / "styles.css").write_text(CSS.replace("  --rail: 184px;", "  --rail: 184px;\n  color: #ff00ff;"))
        [p] = self.colours()
        self.assertIn("colour #ff00ff", p)

    def test_inline_script_nested_asset_and_data_attribute(self):
        (self.site / "index.html").write_text(
            PAGE.replace("</body>", '<i data-fill="#010101"></i><script>x = "#020202";</script></body>'))
        (self.site / "assets" / "extra.css").write_text("b { color: #030303; }\n")
        problems = self.colours()
        for lit in ("#010101", "#020202", "#030303"):
            self.assertTrue(any(lit in p for p in problems), (lit, problems))

    def test_labels_removed_from_text(self):
        (self.site / "index.html").write_text(PAGE.replace("<p>needs-human:security and needs-human:release</p>", ""))
        [p] = self.labels()
        self.assertIn("page text does not name: needs-human:release, needs-human:security", p)

    def test_hyphenated_label(self):
        (self.root / "state" / "workspace.yaml").write_text(WORKSPACE.replace("needs-human:release", "needs-human:release-x"))
        (self.site / "index.html").write_text(PAGE.replace("needs-human:release", "needs-human:release-x")
                                              .replace("needs-human%3Arelease", "needs-human%3Arelease-x"))
        self.assertEqual(self.labels(), [])

    def test_named_colours_in_css(self):
        css = CSS.replace("  --rail: 184px;", "  --rail: 184px;\n  --extra: Red;") + "p { border: 1px solid tomato; }\n"
        (self.site / "styles.css").write_text(css)
        problems = self.colours()
        self.assertTrue(any("--extra: red is not a colour token" in p for p in problems), problems)
        self.assertTrue(any("colour tomato" in p for p in problems), problems)
        (self.site / "main.js").write_text('label.textContent = "red";\n')  # a word in JS is not a colour
        (self.site / "styles.css").write_text(CSS)
        self.assertEqual(self.colours(), [])

    def test_token_redefined_outside_blocks(self):
        (self.site / "styles.css").write_text(CSS + ":root { --bit: #0b0f0e; }\n")
        [p] = self.colours()
        self.assertIn("--bit is redefined outside the two token blocks", p)
        (self.site / "styles.css").write_text(CSS + ":root { --bit: #0b0f0e }\n")  # no trailing ";"
        [p] = self.colours()
        self.assertIn("--bit is redefined outside the two token blocks", p)
        (self.site / "styles.css").write_text(CSS.replace("--bit: #0a7a43;", "--bit: #0a7a43"))
        self.assertEqual(self.colours(), [])  # last declaration of a block without ";"

    def test_workspace_comment_lines_are_skipped(self):
        (self.root / "state" / "workspace.yaml").write_text(
            WORKSPACE.replace("  - 'needs-human:release'", "# a note\n    # another\n  - 'needs-human:release'"))
        self.assertEqual(self.labels(), [])

    def test_logo_drift(self):
        (self.site / "assets" / "logo" / "mark.svg").write_bytes(b"<svg recoloured/>")
        (self.site / "assets" / "logo" / "extra.svg").write_bytes(b"<svg/>")
        problems = self.logos()
        self.assertEqual(len(problems), 2, problems)
        self.assertTrue(any("mark.svg: differs" in p for p in problems))
        self.assertTrue(any("extra.svg: no file of that name" in p for p in problems))

    def test_label_drift(self):
        (self.root / "state" / "workspace.yaml").write_text(
            WORKSPACE.replace("  - 'needs-human:release'\n", "  - 'needs-human:release'\n  - needs-human:spend\n")
        )
        problems = self.labels()
        self.assertEqual(len(problems), 2, problems)  # page text and the search link
        self.assertTrue(all("does not name: needs-human:spend" in p for p in problems))

    def test_extra_label_on_page(self):
        (self.site / "index.html").write_text(PAGE.replace("</p>", " needs-human:vibes</p>"))
        [p] = self.labels()
        self.assertIn("names labels not in", p)

    def test_workspace_labels_parse(self):
        self.assertEqual(cs.escalation_labels(self.root / "state" / "workspace.yaml"),
                         ["needs-human:security", "needs-human:release"])

    def test_cited(self):
        self.assertEqual(cs.cited(self.pages()), ["docs/", "docs/a.md"])


class RealSite(unittest.TestCase):
    def test_repository_site_passes(self):
        self.assertEqual(cs.main([]), 0)


if __name__ == "__main__":
    unittest.main()
