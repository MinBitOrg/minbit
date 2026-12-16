#!/usr/bin/env python3
"""Check that an agent/* PR is traceable: it names a task or run kind, and it adds a ledger entry.

MB-078 (follow-up 8 of docs/reviews/2026-12-14-genesis-dod.md): #139 auto-merged with no task id
and no ledger entry. The `state` CI job runs this on every PR. It fails (exit 1) for a PR whose
branch starts with `agent/` unless BOTH hold:
  1. the branch names a task id (`agent/MB-NNN-<slug>`) or a known run kind
     (`agent/plan-…`, `agent/site-audit-…`, `agent/site-refresh-queue` or `agent/site-refresh-queue-…`);
  2. the PR adds a per-run ledger file `state/ledger/YYYY-MM/<name>.json`.
Branches outside `agent/` are not checked (maintainer and bot PRs).

Usage:
  git diff --no-renames --diff-filter=A --name-only BASE HEAD | \
    python3 scripts/check-agent-pr.py --branch "$GITHUB_HEAD_REF"
Standard library only.
"""
import argparse
import re
import sys

RUN_KINDS = ("plan", "site-audit", "site-refresh-queue")
TASK_BRANCH = re.compile(r"^agent/MB-[0-9]{3,}-.+$")
RUN_BRANCH = re.compile(r"^agent/(?:%s)(?:-.+)?$" % "|".join(re.escape(k) for k in RUN_KINDS))
LEDGER_FILE = re.compile(r"^state/ledger/[0-9]{4}-[0-9]{2}/[^/]+\.json$")


def problems(branch, added_files):
    """Return the list of problems for this branch and its added files (empty = pass)."""
    if not branch.startswith("agent/"):
        return []
    found = []
    if not (TASK_BRANCH.match(branch) or RUN_BRANCH.match(branch)):
        kinds = ", ".join("agent/%s-…" % k for k in RUN_KINDS)
        found.append(
            "branch %s names no task id (agent/MB-NNN-<slug>) and no known run kind (%s)"
            % (branch, kinds)
        )
    if not any(LEDGER_FILE.match(f.strip()) for f in added_files):
        found.append(
            "no ledger entry added: run `minbit ledger …` and commit the new "
            "state/ledger/YYYY-MM/*.json file on this branch"
        )
    return found


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--branch", required=True, help="the PR's head branch")
    args = parser.parse_args(argv)
    added = [line for line in sys.stdin.read().splitlines() if line.strip()]
    found = problems(args.branch, added)
    for p in found:
        print("::error::%s" % p)
    if found:
        return 1
    print("agent PR check passed for %s" % args.branch)
    return 0


if __name__ == "__main__":
    sys.exit(main())
