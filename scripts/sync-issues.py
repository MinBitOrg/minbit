#!/usr/bin/env python3
"""Keep GitHub issues in sync with state/tasks.yaml (the source of truth).

For every task MB-NNN:
  - no issue yet            -> create it (labels, milestone); close it at once if the task is finished
  - task done/cancelled     -> close the open issue (completed / not planned) with a comment linking the PR
  - task not finished       -> reopen the issue if it was closed
Milestones whose tasks are all finished are closed; milestones with open tasks are (re)opened.

Usage: python3 scripts/sync-issues.py [--repo MinBitOrg/minbit] [--dry-run]
Requires: gh (authenticated, or GH_TOKEN in CI), PyYAML. Python 3.9+. Idempotent.
"""
import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parent.parent
FINISHED = {"done": "completed", "cancelled": "not_planned"}
TITLE_ID = re.compile(r"^(MB-\d{3,}):")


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


def body_for(t: dict) -> str:
    deps = ", ".join(t.get("depends_on") or []) or "none"
    return (
        f"Mirrors `state/tasks.yaml` → **{t['id']}** (the state file is the source of truth; "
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

    def do(msg: str, fn, *args, **kw):
        print(("would " if dry else "") + msg)
        return None if dry else fn(*args, **kw)

    tasks = yaml.safe_load((ROOT / "state/tasks.yaml").read_text())["tasks"]
    try:
        milestones = {m["title"]: m for m in paged(f"repos/{repo}/milestones?state=all&per_page=100")}
        labels = {lab["name"] for lab in paged(f"repos/{repo}/labels?per_page=100")}
        issues = {}
        for i in paged(f"repos/{repo}/issues?state=all&per_page=100"):
            m = TITLE_ID.match(i["title"])
            if m and "pull_request" not in i:
                issues.setdefault(m.group(1), i)
    except GhError as e:
        print(f"✗ {e}", file=sys.stderr)
        return 1

    failures = 0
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
        try:
            if issue is None:
                fields = {"title": f"{tid}: {t['title']}", "body": body_for(t),
                          "labels": [f"role:{t['role']}", *(t.get("labels") or [])]}
                ms = milestones.get(t.get("milestone") or "")
                if ms:
                    fields["milestone"] = ms["number"]
                issue = do(f"create issue {tid}", api, f"repos/{repo}/issues", "POST", **fields)
                if issue is None:  # dry run
                    issue = {"number": "?", "state": "open"}
            if finished and issue["state"] == "open":
                note = f"Done in {t['pr']}." if status == "done" and t.get("pr") else f"Task is `{status}` in `state/tasks.yaml`."
                do(f"close #{issue['number']} ({tid}, {status})", api,
                   f"repos/{repo}/issues/{issue['number']}/comments", "POST", body=f"{note} Closed by issue sync.")
                do(f"  state_reason={FINISHED[status]}", api, f"repos/{repo}/issues/{issue['number']}", "PATCH",
                   state="closed", state_reason=FINISHED[status])
            elif not finished and issue["state"] == "closed":
                do(f"reopen #{issue['number']} ({tid}, {status})", api,
                   f"repos/{repo}/issues/{issue['number']}", "PATCH", state="open")
        except GhError as e:
            failures += 1
            print(f"✗ {tid}: {e}", file=sys.stderr)

    for name, ms in milestones.items():
        mine = [t for t in tasks if t.get("milestone") == name]
        if not mine:
            continue
        want = "closed" if all(t["status"] in FINISHED for t in mine) else "open"
        if ms.get("state") != want and ms.get("number"):
            try:
                do(f"milestone {name} -> {want}", api, f"repos/{repo}/milestones/{ms['number']}", "PATCH", state=want)
            except GhError as e:
                failures += 1
                print(f"✗ milestone {name}: {e}", file=sys.stderr)

    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
