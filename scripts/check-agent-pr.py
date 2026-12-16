#!/usr/bin/env python3
"""Check that an agent/* PR is traceable: it names a task or run kind, and it adds a ledger entry.

MB-078 (follow-up 8 of docs/reviews/2026-12-14-genesis-dod.md): #139 auto-merged with no task id
and no ledger entry. The `state` CI job runs this on every PR. It fails (exit 1) for a PR whose
branch starts with `agent/` unless ALL hold:
  1. the branch names an existing task (`agent/MB-NNN-<slug>` with `state/tasks/MB-NNN.yaml`
     present) or a known run kind (`agent/<kind>` or `agent/<kind>-…`, kinds in RUN_KINDS);
  2. the PR adds a per-run ledger file `state/ledger/YYYY-MM/<name>.json`;
  3. the PR deletes (or renames away) no ledger file, so a rename cannot pose as a new entry.
Branches outside `agent/` are not checked (maintainer and bot PRs).

Input on stdin: `git diff --no-renames --name-status -z BASE HEAD` (NUL-separated, so a path
containing a newline cannot pose as a ledger path).

Usage:
  git diff --no-renames --name-status -z BASE HEAD | \
    python3 scripts/check-agent-pr.py --branch "$GITHUB_HEAD_REF" [--tasks state/tasks]
Standard library only.
"""
import argparse
import os
import re
import sys

# plan, site-audit, site-refresh-queue: heartbeat run kinds (genesis/heartbeat-prompt.md step 4);
# lifecycle: the exit-4 stop PR (ADR-0012); genesis: genesis-prompt.md's agent/genesis-fixes.
RUN_KINDS = ("plan", "site-audit", "site-refresh-queue", "lifecycle", "genesis")
TASK_BRANCH = re.compile(r"^agent/(MB-[0-9]{3,})-.+$")
RUN_BRANCH = re.compile(r"^agent/(?:%s)(?:-.+)?$" % "|".join(re.escape(k) for k in RUN_KINDS))
LEDGER_FILE = re.compile(r"\Astate/ledger/[0-9]{4}-[0-9]{2}/[^/\s]+\.json\Z")


def parse_name_status(raw):
    """Parse `git diff --name-status -z` output into (status, path) pairs."""
    parts = raw.split("\0")
    if parts and parts[-1] == "":
        parts.pop()
    changes = []
    i = 0
    while i + 1 < len(parts):
        changes.append((parts[i], parts[i + 1]))
        i += 2
    return changes


def problems(branch, changes, task_exists):
    """Return the problems for this branch and its (status, path) changes (empty = pass).

    task_exists(task_id) says whether state/tasks/<task_id>.yaml exists.
    """
    if not branch.startswith("agent/"):
        return []
    found = []
    task = TASK_BRANCH.match(branch)
    if task:
        if not task_exists(task.group(1)):
            found.append(
                "branch %s names task %s, but state/tasks/%s.yaml does not exist"
                % (branch, task.group(1), task.group(1))
            )
    elif not RUN_BRANCH.match(branch):
        kinds = ", ".join("agent/%s-…" % k for k in RUN_KINDS)
        found.append(
            "branch %s names no task id (agent/MB-NNN-<slug>) and no known run kind (%s)"
            % (branch, kinds)
        )
    if not any(s == "A" and LEDGER_FILE.match(p) for s, p in changes):
        found.append(
            "no ledger entry added: run `minbit ledger …` and commit the new "
            "state/ledger/YYYY-MM/*.json file on this branch"
        )
    removed = [p for s, p in changes if s == "D" and p.startswith("state/ledger/")]
    for p in removed:
        found.append("ledger file %s is deleted or renamed: ledger history is never removed" % p)
    return found


def main(argv=None, stdin=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--branch", required=True, help="the PR's head branch")
    parser.add_argument("--tasks", default="state/tasks", help="the task directory of the PR tree")
    args = parser.parse_args(argv)
    raw = (stdin or sys.stdin.buffer).read()
    if isinstance(raw, bytes):
        raw = raw.decode("utf-8", "surrogateescape")
    changes = parse_name_status(raw)
    found = problems(
        args.branch,
        changes,
        lambda tid: os.path.isfile(os.path.join(args.tasks, tid + ".yaml")),
    )
    for p in found:
        print("::error::%s" % p)
    if found:
        return 1
    print("agent PR check passed for %s" % args.branch)
    return 0


if __name__ == "__main__":
    sys.exit(main())
