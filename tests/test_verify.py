"""Exercise the verification command and inject deterministic tool failures."""
from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch


ROOT = Path(__file__).resolve().parents[1]
VERIFY = ROOT / "scripts" / "verify.py"


def run(*args):
    return subprocess.run(
        [sys.executable, str(VERIFY), *args], cwd=ROOT.parent,
        capture_output=True, text=True, timeout=30,
    )


class VerificationTests(unittest.TestCase):
    def test_help_lists_selectors(self):
        result = run("--help")
        self.assertEqual(result.returncode, 0, result.stderr)
        for selector in ("all", "infra", "nvim", "rust", "ledger", "contracts", "editor", "lua", "owner"):
            self.assertIn(selector, result.stdout)

    def test_invalid_selector_or_misplaced_feature_fails(self):
        for args in (("unknown",), ("infra", "A01"), ("editor", "B01")):
            with self.subTest(args=args):
                result = run(*args)
                self.assertEqual(result.returncode, 2)
                self.assertIn("usage:", result.stderr)

    def test_editor_feature_runs_only_its_own_headless_test(self):
        module = runpy.run_path(str(VERIFY))
        run_selector = module["run"]
        check = Mock()
        with tempfile.TemporaryDirectory() as directory:
            with patch.dict(run_selector.__globals__, check=check):
                run_selector("editor", Path(directory), "A01")
        args = check.call_args.args
        self.assertEqual(args[0], "nvim")
        self.assertIn("--headless", args)
        self.assertEqual(args[-1], ROOT / "tests/phase1/render.lua")
        self.assertEqual(check.call_count, 1)

    def test_missing_tool_fails_cleanly(self):
        main = runpy.run_path(str(VERIFY))["main"]
        for selector, binary in (("nvim", "nvim"), ("rust", "rustc")):
            with self.subTest(selector=selector), patch.object(sys, "argv", [str(VERIFY), selector]):
                stderr = StringIO()
                with patch("subprocess.run", side_effect=FileNotFoundError(binary)) as launch:
                    with redirect_stderr(stderr), redirect_stdout(StringIO()):
                        self.assertEqual(main(), 1)
                self.assertEqual(launch.call_args.args[0][0], binary)
                self.assertIn(binary, stderr.getvalue())

    def test_ci_annotation_preserves_failure_diagnostics(self):
        main = runpy.run_path(str(VERIFY))["main"]
        result = subprocess.CalledProcessError(1, ["nvim"], output="failed probe\n100% diagnostic")
        output = StringIO()
        with patch.dict(os.environ, GITHUB_ACTIONS="true"):
            with patch.object(sys, "argv", [str(VERIFY), "editor", "A01"]):
                with patch("subprocess.run", side_effect=result):
                    with redirect_stderr(StringIO()), redirect_stdout(output):
                        self.assertEqual(main(), 1)
        self.assertIn("::error::", output.getvalue())
        self.assertIn("failed probe%0A100%25 diagnostic", output.getvalue())


if __name__ == "__main__":
    unittest.main()
