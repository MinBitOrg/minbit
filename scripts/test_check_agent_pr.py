"""Tests for check-agent-pr.py. Run: python3 -m unittest discover -s scripts -p 'test_*.py'"""
import importlib.util
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location("check_agent_pr", Path(__file__).with_name("check-agent-pr.py"))
cap = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(cap)

LEDGER = ["state/ledger/2026-12/20261216T212000Z-MB-078.json", "scripts/x.py"]
NO_LEDGER = ["scripts/x.py", "state/tasks/MB-078.yaml"]

KNOWN = [
    "agent/MB-078-ci-branch-ledger",
    "agent/plan-live-ops-gaps",
    "agent/site-audit-20261215",
    "agent/site-refresh-queue-20261216T062410Z",
    "agent/site-refresh-queue",
]
UNKNOWN = ["agent/MB-gate-followup", "agent/sync-issues", "agent/MB-78", "agent/planner-x", "agent/site-auditx"]


class AgentPrCheck(unittest.TestCase):
    def test_known_branch_with_ledger_passes(self):
        for b in KNOWN:
            with self.subTest(b):
                self.assertEqual(cap.problems(b, LEDGER), [])

    def test_known_branch_without_ledger_fails(self):
        for b in KNOWN:
            with self.subTest(b):
                p = cap.problems(b, NO_LEDGER)
                self.assertEqual(len(p), 1)
                self.assertIn("no ledger entry", p[0])

    def test_unknown_branch_with_ledger_fails(self):
        for b in UNKNOWN:
            with self.subTest(b):
                p = cap.problems(b, LEDGER)
                self.assertEqual(len(p), 1)
                self.assertIn("names no task id", p[0])

    def test_unknown_branch_without_ledger_fails_twice(self):
        for b in UNKNOWN:
            with self.subTest(b):
                self.assertEqual(len(cap.problems(b, NO_LEDGER)), 2)

    def test_non_agent_branch_is_not_checked(self):
        self.assertEqual(cap.problems("maurobdata-patch-1", []), [])
        self.assertEqual(cap.problems("dependabot/cargo/x", NO_LEDGER), [])

    def test_only_per_run_ledger_files_count(self):
        for f in ["state/ledger/2026-12.jsonl", "state/ledger/2026-12/sub/x.json",
                  "state/ledger/README.md", "docs/state/ledger/2026-12/x.json"]:
            with self.subTest(f):
                self.assertTrue(cap.problems("agent/MB-078-x", [f]))

    def test_main_exit_codes(self):
        import io
        import sys
        old = sys.stdin
        try:
            sys.stdin = io.StringIO("\n".join(LEDGER) + "\n")
            self.assertEqual(cap.main(["--branch", "agent/MB-078-x"]), 0)
            sys.stdin = io.StringIO("")
            self.assertEqual(cap.main(["--branch", "agent/MB-078-x"]), 1)
        finally:
            sys.stdin = old


if __name__ == "__main__":
    unittest.main()
