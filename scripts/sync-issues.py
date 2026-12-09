#!/usr/bin/env python3
"""Keep GitHub issues in sync with state/tasks/ (one file per task, the source of truth).

For every task MB-NNN:
  - no issue yet            -> create it (labels, milestone); close it at once if the task is finished
  - issue exists            -> update title, body and milestone if they differ; add missing labels
  - task done/cancelled     -> close the open issue (completed / not planned) with a comment linking the PR
  - task not finished       -> reopen the issue if it was closed
Milestones whose tasks are all finished are closed; milestones with open tasks are (re)opened.
A milestone is not closed in a run where one of its tasks failed to sync.
Tasks are never deleted from state/tasks/ (they are cancelled), and CI fails a PR that deletes one.
An issue that still has no task file (e.g. from before that check) is only reported as a warning,
never edited or closed (MB-039).
Just before creating an issue, issues changed since the run started are listed again and matched by
task id. This narrows, but cannot close, the window in which two overlapping runs (e.g. a manual one
next to CI; CI runs are serialized by the workflow's concurrency group) both create it (MB-039).

Usage: python3 scripts/sync-issues.py [--repo MinBitOrg/minbit] [--dry-run]
Only the first-party repo is accepted (CLAUDE.md: no outbound actions on other repositories).
Requires: gh (authenticated, or GH_TOKEN in CI), PyYAML. Python 3.9+. Idempotent.
"""
import argparse
import json
import os
import re
import subprocess
import sys
from datetime import datetime, timedelta, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FINISHED = {"done": "completed", "cancelled": "not_planned"}
TITLE_ID = re.compile(r"^(MB-[0-9]{3,}):")
BODY_ID = re.compile(r"→ \*\*(MB-[0-9]{3,})\*\*")  # stable marker written by body_for()
ALLOWED_REPOS = {"MinBitOrg/minbit"}
TITLE_MAX = 256  # GitHub's issue-title limit
CLOCK_SKEW = timedelta(minutes=5)  # margin on the run start used for the pre-create re-check


class GhError(RuntimeError):
    pass


def gh(*args: str) -> str:
    proc = subprocess.run(["gh", *args], capture_output=True, text=True)
    if proc.returncode != 0:
        raise GhError(f"gh {' '.join(args[:3])}: {(proc.stderr or proc.stdout).strip()}")
    return proc.stdout


def api(path: str, method: str = "GET", **fields) -> object:
    args = ["api", path, "-X", method]
    for k, v in fields.items():
        if isinstance(v, list):
            for item in v:
                args += ["-f", f"{k}[]={item}"]
        elif isinstance(v, int) and not isinstance(v, bool):
            args += ["-F", f"{k}={v}"]
        else:
            args += ["-f", f"{k}={v}"]
    out = gh(*args)
    return json.loads(out) if out.strip() else None


def paged(path: str) -> list:
    out = gh("api", "--paginate", path)
    # --paginate concatenates JSON arrays: "[...][...]"
    return [x for chunk in out.replace("][", "]\n[").splitlines() for x in json.loads(chunk)]


def task_id_of(issue: dict):
    """The task id an issue mirrors (title prefix, else the body marker), or None for other issues."""
    if "pull_request" in issue:
        return None
    m = TITLE_ID.match(issue.get("title") or "") or BODY_ID.search(issue.get("body") or "")
    return m.group(1) if m else None


def index_issues(raw: list) -> dict:
    """Map task id -> the first listed issue that mirrors it."""
    issues = {}
    for i in raw:
        tid = task_id_of(i)
        if tid:
            issues.setdefault(tid, i)
    return issues


def _numeric_key(tid: str) -> tuple:
    """Numeric order of a task id's digits without int(): issue text is untrusted, and int()
    raises on more than 4300 digits. Leading zeros are ignored (MB-0001 sorts before MB-002)."""
    digits = tid.split("-", 1)[1].lstrip("0") or "0"
    return (len(digits), digits)


def orphans(raw: list, task_ids: set) -> list:
    """(task id, issue) for every mirrored issue whose task file does not exist, duplicates included,
    by task number then issue number."""
    found = ((task_id_of(i), i) for i in raw)
    return sorted(
        ((tid, i) for tid, i in found if tid and tid not in task_ids),
        key=lambda x: (*_numeric_key(x[0]), x[1]["number"]),
    )


def report_orphans(raw: list, task_ids: set) -> None:
    """Warn about orphaned issues. Reported, not fixed: the sync never edits or closes them."""
    in_actions = os.environ.get("GITHUB_ACTIONS") == "true"
    for tid, i in orphans(raw, task_ids):
        msg = (f"issue #{i['number']} mirrors {tid}, but state/tasks/{tid}.yaml is missing "
               f"(restore it with status: cancelled)")
        if in_actions:
            print(f"::warning::{msg}")  # workflow commands are read from stdout
        else:
            print(f"⚠ {msg}", file=sys.stderr)


def recheck(repo: str, tid: str, since: str):
    """The issue for `tid` among issues created or updated since `since` (ISO 8601), or None.

    Uses the issues list (not search, whose index lags), so an issue another run created after
    this run's first listing is found.
    """
    for i in paged(f"repos/{repo}/issues?state=all&since={since}&per_page=100"):
        if task_id_of(i) == tid:
            return i
    return None


def load_tasks() -> list:
    import yaml  # imported here so the tests run without PyYAML

    return sorted(
        (yaml.safe_load(p.read_text()) for p in (ROOT / "state/tasks").glob("*.yaml")),
        key=lambda t: int(t["id"].split("-")[1]),
    )


def title_for(t: dict) -> str:
    title = f"{t['id']}: {t['title']}"
    return title if len(title) <= TITLE_MAX else title[: TITLE_MAX - 1] + "…"


def body_for(t: dict) -> str:
    deps = ", ".join(t.get("depends_on") or []) or "none"
    return (
        f"Mirrors `state/tasks/{t['id']}.yaml` → **{t['id']}** (the state file is the source of truth; "
        f"this issue is synced by `scripts/sync-issues.py`).\n\n"
        f"- Role: `{t['role']}`\n- Priority: {t['priority']}\n- Milestone: `{t.get('milestone', '-')}`\n"
        f"- Depends on: {deps}\n"
    )


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", default="MinBitOrg/minbit")
    ap.add_argument("--dry-run", action="store_true")
    a = ap.parse_args()
    repo, dry = a.repo, a.dry_run
    if repo not in ALLOWED_REPOS:
        print(f"✗ --repo {repo}: only {', '.join(sorted(ALLOWED_REPOS))} is allowed", file=sys.stderr)
        return 2

    def do(msg: str, fn, *args, **kw):
        print(("would " if dry else "") + msg)
        return None if dry else fn(*args, **kw)

    tasks = load_tasks()
    since = (datetime.now(timezone.utc) - CLOCK_SKEW).strftime("%Y-%m-%dT%H:%M:%SZ")
    try:
        milestones = {m["title"]: m for m in paged(f"repos/{repo}/milestones?state=all&per_page=100")}
        labels = {lab["name"] for lab in paged(f"repos/{repo}/labels?per_page=100")}
        raw_issues = paged(f"repos/{repo}/issues?state=all&per_page=100")
        issues = index_issues(raw_issues)
    except GhError as e:
        print(f"✗ {e}", file=sys.stderr)
        return 1

    report_orphans(raw_issues, {t["id"] for t in tasks})

    failures = 0
    failed_tasks = set()
    for name in sorted({t["milestone"] for t in tasks if t.get("milestone")} - set(milestones)):
        try:
            ms = do(f"create milestone {name}", api, f"repos/{repo}/milestones", "POST", title=name)
            if ms:
                milestones[name] = ms
        except GhError as e:
            failures += 1
            print(f"✗ milestone {name}: {e}", file=sys.stderr)
    for name in sorted({f"role:{t['role']}" for t in tasks} | {l for t in tasks for l in t.get("labels") or []}) :
        if name not in labels:
            try:
                do(f"create label {name}", gh, "label", "create", name, "--repo", repo, "--force")
            except GhError as e:
                failures += 1
                print(f"✗ label {name}: {e}", file=sys.stderr)

    for t in tasks:
        tid, status = t["id"], t["status"]
        finished = status in FINISHED
        issue = issues.get(tid)
        want_labels = [f"role:{t['role']}", *(t.get("labels") or [])]
        ms = milestones.get(t.get("milestone") or "")
        try:
            if issue is None and not dry:
                issue = recheck(repo, tid, since)
                if issue is not None:
                    print(f"found #{issue['number']} ({tid}) created by another run; not creating it again")
            if issue is None:
                fields = {"title": title_for(t), "body": body_for(t), "labels": want_labels}
                if ms and ms.get("number"):
                    fields["milestone"] = ms["number"]
                issue = do(f"create issue {tid}", api, f"repos/{repo}/issues", "POST", **fields)
                if issue is None:  # dry run
                    issue = {"number": "?", "state": "open"}
            else:
                n = issue["number"]
                upd = {}
                if issue.get("title") != title_for(t):
                    upd["title"] = title_for(t)
                # Text appended after the managed body (e.g. a footer) is kept.
                if not (issue.get("body") or "").replace("\r\n", "\n").startswith(body_for(t).rstrip()):
                    upd["body"] = body_for(t)
                if ms and ms.get("number") and (issue.get("milestone") or {}).get("number") != ms["number"]:
                    upd["milestone"] = ms["number"]
                if upd:
                    do(f"update #{n} ({tid}): {', '.join(upd)}", api, f"repos/{repo}/issues/{n}", "PATCH", **upd)
                have = {lab["name"] for lab in issue.get("labels") or []}
                missing = [lab for lab in want_labels if lab not in have]
                if missing:
                    do(f"label #{n} ({tid}): {', '.join(missing)}", api,
                       f"repos/{repo}/issues/{n}/labels", "POST", labels=missing)
            if finished and issue["state"] == "open":
                note = f"Done in {t['pr']}." if status == "done" and t.get("pr") else f"Task is `{status}` in `state/tasks/{tid}.yaml`."
                # Close first, then comment: a failed close is retried next run without a duplicate comment.
                do(f"close #{issue['number']} ({tid}, {status}, state_reason={FINISHED[status]})", api,
                   f"repos/{repo}/issues/{issue['number']}", "PATCH", state="closed", state_reason=FINISHED[status])
                do(f"  comment on #{issue['number']}", api,
                   f"repos/{repo}/issues/{issue['number']}/comments", "POST", body=f"{note} Closed by issue sync.")
            elif finished and issue.get("state_reason") not in (None, FINISHED[status]):
                do(f"state_reason #{issue['number']} ({tid}) -> {FINISHED[status]}", api,
                   f"repos/{repo}/issues/{issue['number']}", "PATCH", state="closed", state_reason=FINISHED[status])
            elif not finished and issue["state"] == "closed":
                do(f"reopen #{issue['number']} ({tid}, {status})", api,
                   f"repos/{repo}/issues/{issue['number']}", "PATCH", state="open")
        except GhError as e:
            failures += 1
            failed_tasks.add(tid)
            print(f"✗ {tid}: {e}", file=sys.stderr)

    for name, ms in milestones.items():
        mine = [t for t in tasks if t.get("milestone") == name]
        if not mine:
            continue
        want = "closed" if all(t["status"] in FINISHED for t in mine) else "open"
        if want == "closed" and any(t["id"] in failed_tasks for t in mine):
            print(f"✗ milestone {name}: left as is, a task issue failed to sync", file=sys.stderr)
            continue
        if ms.get("state") != want and ms.get("number"):
            try:
                do(f"milestone {name} -> {want}", api, f"repos/{repo}/milestones/{ms['number']}", "PATCH", state=want)
            except GhError as e:
                failures += 1
                print(f"✗ milestone {name}: {e}", file=sys.stderr)

    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
