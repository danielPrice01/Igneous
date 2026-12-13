"""Regression checks for the planning gate, using a disposable specification."""

import unittest
from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import check_ledger


class LedgerTests(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        self.spec = root / "AGENTS.md"
        self.spec.write_text("- A01 E: first\n- B02 H: second\n", encoding="utf-8")
        (root / "docs").mkdir()
        self.path = root / "docs/features.md"
        override = patch.object(check_ledger, "ROOT", root)
        override.start()
        self.addCleanup(override.stop)

    def check_rows(self, *rows):
        header = "| ID | Priority | Accountable agent | Dependencies | Phase | Actual status / evidence |\n"
        self.path.write_text(header + "\n".join(rows), encoding="utf-8")
        with redirect_stdout(StringIO()):
            check_ledger.check()

    def test_later_listed_prerequisite(self):
        self.check_rows("| A01 | E | Renderer | B02 | 2 | Open |",
                        "| B02 | H | Metadata | P0 | 2–4 | Open |")

    def test_missing_duplicate_unknown_and_cyclic(self):
        first = "| A01 | E | Renderer | P0 | 2 | Open |"
        second = "| B02 | H | Metadata | P0 | 2 | Open |"
        cases = (
            ([first], "missing"),
            ([first, first, second], "extra entries"),
            ([first.replace("P0", "X00"), second], "unknown dependencies"),
            ([first.replace("P0", "B02"), second.replace("P0", "A01")], "cycle"),
            ([first.replace(" E ", " M "), second], "priority"),
            ([first.replace("Renderer", "TBD"), second], "accountable"),
        )
        for rows, diagnostic in cases:
            with self.subTest(rows=rows), self.assertRaisesRegex(ValueError, diagnostic):
                self.check_rows(*rows)

    def test_first_slice_cannot_consume_a_later_prerequisite(self):
        with self.assertRaisesRegex(ValueError, "A01.*B02.*later"):
            self.check_rows("| A01 | E | Renderer | B02 | 2–4 | Open |",
                            "| B02 | H | Metadata | P0 | 3 | Open |")

    def test_future_approval(self):
        for feature in ("E09", "E10"):
            self.spec.write_text(f"- {feature} F: future\n", encoding="utf-8")
            prefix = f"| {feature} | F | Research | P0 |"
            self.check_rows(prefix + " Future | Unapproved: scope pending |")
            for phase, status in [("6", "Unapproved"), ("Future", "Complete"),
                                  ("6", "Owner approval pending")]:
                with self.subTest(feature=feature, phase=phase, status=status):
                    with self.assertRaisesRegex(ValueError, "approval"):
                        self.check_rows(f"{prefix} {phase} | {status} |")
            self.check_rows(prefix + " 6 | Owner approval: [decision](decision.md); Open |")

    def test_scheduled_feature_cannot_require_unscheduled_work(self):
        self.spec.write_text("- A01 E: first\n- E09 F: future\n", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "A01.*E09.*unscheduled"):
            self.check_rows("| A01 | E | Renderer | E09 | 6 | Open |",
                            "| E09 | F | Research | P0 | Future | Unapproved |")

    def test_phase_closure_requires_independent_skill_evidence(self):
        rows = ["| A01 | E | Renderer | P0 | 1 | Open |",
                "| B02 | H | Metadata | P0 | 2 | Open |",
                "| Phase | Integrated candidate and suite | Skill update and independent verification | Closure |"]
        self.check_rows(*rows, "| 0 | Pending | Pending | Open |")
        self.check_rows(*rows, "| 0 | Tested | Verified by Ada: [review](review.md) | Closed |")
        for status in ("Closed", "Complete"):
            for evidence in ("", "Pending independent review", "Updated by author; pending review"):
                with self.subTest(status=status, evidence=evidence):
                    with self.assertRaisesRegex(ValueError, "independent skill"):
                        self.check_rows(*rows, f"| 0 | Tested | {evidence} | {status} |")


if __name__ == "__main__":
    unittest.main()
