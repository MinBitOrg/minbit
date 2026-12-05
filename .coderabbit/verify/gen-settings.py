#!/usr/bin/env python3
"""Regenerate settings.json from the Verify scripts (for `coderabbit verify setup configure`).

Usage: python3 .coderabbit/verify/gen-settings.py [--check]
--check exits 1 if settings.json is out of date instead of rewriting it.
"""
import json
import pathlib
import sys

DIR = pathlib.Path(__file__).resolve().parent
settings = {
    "setupScript": (DIR / "setup.sh").read_text(),
    "startupScript": (DIR / "startup.sh").read_text(),
    "startupInstructions": (DIR / "startup-instructions.md").read_text(),
    "variables": [
        {"name": "PORT", "value": "8080"},
        {"name": "NODE_MAJOR", "value": "22"},
    ],
}
text = json.dumps(settings, indent=2) + "\n"
target = DIR / "settings.json"
if "--check" in sys.argv:
    if not target.exists() or target.read_text() != text:
        print("settings.json is out of date: run python3 .coderabbit/verify/gen-settings.py", file=sys.stderr)
        sys.exit(1)
    print("settings.json up to date")
else:
    target.write_text(text)
