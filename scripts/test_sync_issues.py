"""Tests for sync-issues.py (MB-039). Run: python3 -m unittest discover -s scripts -p 'test_*.py'

No network and no PyYAML: gh calls and the task loader are replaced with fakes.
"""
import contextlib
import importlib.util
import io
import sys
import unittest
from pathlib import Path
from unittest import mock

SPEC = importlib.util.spec_from_file_location("sync_issues", Path(__file__).with_name("sync-issues.py"))
si = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(si)

TASK = {"id": "MB-007", "title": "Do a thing", "role": "builder", "priority": 2,
        "milestone": "live", "status": "queued", "depends_on": [], "labels": []}


def issue(number, title, body="", state="open", **extra):
    return {"number": number, "title": title, "body": body, "state": state, "labels": [], **extra}


class TaskIdOf(unittest.TestCase):
    def test_title_prefix(self):
        self.assertEqual(si.task_id_of(issue(1, "MB-012: x")), "MB-012")

    def test_body_marker_when_title_was_edited(self):
        self.assertEqual(si.task_id_of(issue(1, "renamed", si.body_for(TASK))), "MB-007")

    def test_only_ascii_digits_make_a_task_id(self):
        self.assertIsNone(si.task_id_of(issue(1, "MB-\u0660\u0660\u0661: x")))
        self.assertIsNone(si.task_id_of(issue(2, "x", "\u2192 **MB-\u0661\u0662\u0663**")))

    def test_other_issue_and_pull_request(self):
        self.assertIsNone(si.task_id_of(issue(1, "MinBit digest")))
        self.assertIsNone(si.task_id_of(issue(2, "MB-012: x", pull_request={})))


class Orphans(unittest.TestCase):
    def test_reports_issues_without_task_file_in_task_order(self):
        raw = [issue(3, "MB-100: a"), issue(4, "MB-007: b"), issue(5, "MB-020: c"), issue(6, "digest")]
        got = [(tid, i["number"]) for tid, i in si.orphans(raw, {"MB-007"})]
        self.assertEqual(got, [("MB-020", 5), ("MB-100", 3)])

    def test_oversized_task_number_in_an_issue_does_not_crash(self):
        huge = "MB-" + "9" * 4301
        raw = [issue(7, "x", f"→ **{huge}**"), issue(8, "MB-1000: b"), issue(9, "MB-020: c")]
        self.assertEqual([i["number"] for _, i in si.orphans(raw, set())], [9, 8, 7])

    def test_leading_zeros_keep_numeric_order(self):
        raw = [issue(1, "MB-002: a"), issue(2, "MB-0001: b")]
        self.assertEqual([i["number"] for _, i in si.orphans(raw, set())], [2, 1])

    def test_reports_every_duplicate_of_an_orphan(self):
        raw = [issue(9, "MB-100: a"), issue(3, "MB-100: a again")]
        self.assertEqual([i["number"] for _, i in si.orphans(raw, set())], [3, 9])

    def test_first_listed_issue_wins(self):
        issues = si.index_issues([issue(9, "MB-007: new"), issue(2, "MB-007: old")])
        self.assertEqual(issues["MB-007"]["number"], 9)


class Recheck(unittest.TestCase):
    def test_lists_issues_since_run_start_and_matches_by_id(self):
        calls = []

        def paged(path):
            calls.append(path)
            return [issue(1, "MB-008: other"), issue(2, "x", pull_request={}), issue(3, "MB-007: it")]

        with mock.patch.object(si, "paged", paged):
            self.assertEqual(si.recheck("MinBitOrg/minbit", "MB-007", "2026-12-09T10:00:00Z")["number"], 3)
            self.assertIsNone(si.recheck("MinBitOrg/minbit", "MB-099", "2026-12-09T10:00:00Z"))
        self.assertIn("since=2026-12-09T10:00:00Z", calls[0])
        self.assertTrue(calls[0].startswith("repos/MinBitOrg/minbit/issues?state=all"))


class Main(unittest.TestCase):
    def run_main(self, first_listing, later_listing, tasks=(TASK,)):
        """Run main() against fakes; return (exit code, POST/PATCH calls, stderr)."""
        listings = {"issues": [first_listing, later_listing]}
        writes = []

        def paged(path):
            if "/milestones" in path:
                return [{"title": "live", "number": 1, "state": "open"}]
            if "/labels" in path:
                return [{"name": "role:builder"}]
            return listings["issues"].pop(0)

        def api(path, method="GET", **fields):
            writes.append((method, path, fields))
            return {"number": 42, "state": "open"}

        err = io.StringIO()
        with mock.patch.object(si, "paged", paged), mock.patch.object(si, "api", api), \
                mock.patch.object(si, "load_tasks", lambda: list(tasks)), \
                mock.patch.object(sys, "argv", ["sync-issues.py"]), \
                mock.patch.dict(si.os.environ, {"GITHUB_ACTIONS": ""}), \
                contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(err):
            code = si.main()
        return code, writes, err.getvalue()

    def test_does_not_create_an_issue_another_run_just_created(self):
        other_run = issue(41, si.title_for(TASK), si.body_for(TASK), milestone={"number": 1},
                          labels=[{"name": "role:builder"}])
        code, writes, _ = self.run_main([], [other_run])
        self.assertEqual(code, 0)
        self.assertEqual(writes, [])

    def test_creates_the_issue_when_the_recheck_finds_none(self):
        code, writes, _ = self.run_main([], [])
        self.assertEqual(code, 0)
        self.assertEqual([(m, p) for m, p, _ in writes], [("POST", "repos/MinBitOrg/minbit/issues")])

    def test_warns_about_an_issue_whose_task_file_is_missing(self):
        mirrored = issue(41, si.title_for(TASK), si.body_for(TASK), milestone={"number": 1},
                         labels=[{"name": "role:builder"}])
        code, writes, err = self.run_main([mirrored, issue(50, "MB-123: gone")], [])
        self.assertEqual(code, 0)
        self.assertEqual(writes, [])  # reported, never closed or edited
        self.assertIn("issue #50 mirrors MB-123, but state/tasks/MB-123.yaml is missing", err)

    def test_orphan_warning_is_an_actions_annotation_on_stdout(self):
        out = io.StringIO()
        with mock.patch.dict(si.os.environ, {"GITHUB_ACTIONS": "true"}), contextlib.redirect_stdout(out):
            si.report_orphans([issue(50, "MB-123: gone")], set())
        self.assertIn("::warning::issue #50 mirrors MB-123", out.getvalue())


if __name__ == "__main__":
    unittest.main()
