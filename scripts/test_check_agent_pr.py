"""Tests for check-agent-pr.py. Run: python3 -m unittest discover -s scripts -p 'test_*.py'"""
import importlib.util
import io
import tempfile
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location("check_agent_pr", Path(__file__).with_name("check-agent-pr.py"))
cap = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(cap)

LEDGER = [("A", "state/ledger/2026-12/20261216T212000Z-MB-078.json"), ("M", "scripts/x.py")]
NO_LEDGER = [("A", "scripts/x.py"), ("M", "state/tasks/MB-078.yaml")]


def exists(tid):
    return tid == "MB-078"


KNOWN = [
    "agent/MB-078-ci-branch-ledger",
    "agent/plan-live-ops-gaps",
    "agent/site-audit-20261215",
    "agent/site-refresh-queue-20261216T062410Z",
    "agent/site-refresh-queue",
    "agent/lifecycle-live-done",
    "agent/genesis-fixes",
]
UNKNOWN = ["agent/MB-gate-followup", "agent/sync-issues", "agent/MB-78", "agent/planner-x", "agent/site-auditx"]


class AgentPrCheck(unittest.TestCase):
    def test_known_branch_with_ledger_passes(self):
        for b in KNOWN:
            with self.subTest(b):
                self.assertEqual(cap.problems(b, LEDGER, exists), [])

    def test_known_branch_without_ledger_fails(self):
        for b in KNOWN:
            with self.subTest(b):
                p = cap.problems(b, NO_LEDGER, exists)
                self.assertEqual(len(p), 1)
                self.assertIn("no ledger entry", p[0])

    def test_unknown_branch_with_ledger_fails(self):
        for b in UNKNOWN:
            with self.subTest(b):
                p = cap.problems(b, LEDGER, exists)
                self.assertEqual(len(p), 1)
                self.assertIn("names no task id", p[0])

    def test_unknown_branch_without_ledger_fails_twice(self):
        for b in UNKNOWN:
            with self.subTest(b):
                self.assertEqual(len(cap.problems(b, NO_LEDGER, exists)), 2)

    def test_task_branch_for_missing_task_fails(self):
        p = cap.problems("agent/MB-999-made-up", LEDGER, exists)
        self.assertEqual(len(p), 1)
        self.assertIn("does not exist", p[0])

    def test_non_agent_branch_is_not_checked(self):
        self.assertEqual(cap.problems("maurobdata-patch-1", [], exists), [])
        self.assertEqual(cap.problems("dependabot/cargo/x", NO_LEDGER, exists), [])

    def test_only_added_per_run_ledger_files_count(self):
        for s, f in [("A", "state/ledger/2026-12.jsonl"), ("A", "state/ledger/2026-12/sub/x.json"),
                     ("A", "state/ledger/README.md"), ("A", "docs/state/ledger/2026-12/x.json"),
                     ("M", "state/ledger/2026-12/x.json"), ("A", "state/ledger/2026-12/x.json\n"),
                     ("A", " state/ledger/2026-12/x.json")]:
            with self.subTest(f):
                self.assertTrue(cap.problems("agent/MB-078-x", [(s, f)], exists))

    def test_renamed_ledger_file_fails(self):
        # --no-renames shows a rename as delete + add.
        changes = [("D", "state/ledger/2026-12/old.json"), ("A", "state/ledger/2026-12/new.json")]
        p = cap.problems("agent/MB-078-x", changes, exists)
        self.assertEqual(len(p), 1)
        self.assertIn("deleted or renamed", p[0])

    def test_parse_name_status_keeps_newlines_in_paths(self):
        raw = "A\0a\nstate/ledger/2026-12/x.json\0M\0b.py\0"
        self.assertEqual(cap.parse_name_status(raw),
                         [("A", "a\nstate/ledger/2026-12/x.json"), ("M", "b.py")])
        self.assertTrue(cap.problems("agent/MB-078-x", cap.parse_name_status(raw), exists))

    def test_main_exit_codes(self):
        with tempfile.TemporaryDirectory() as d:
            Path(d, "MB-078.yaml").write_text("id: MB-078\n")
            ok = io.BytesIO(b"A\0state/ledger/2026-12/x.json\0")
            self.assertEqual(cap.main(["--branch", "agent/MB-078-x", "--tasks", d], ok), 0)
            self.assertEqual(cap.main(["--branch", "agent/MB-078-x", "--tasks", d], io.BytesIO(b"")), 1)
            ok.seek(0)
            self.assertEqual(cap.main(["--branch", "agent/MB-079-x", "--tasks", d], ok), 1)


if __name__ == "__main__":
    unittest.main()
