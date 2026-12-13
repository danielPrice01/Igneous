"""Exercise the verification command and inject deterministic tool failures."""
from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
from pathlib import Path
import runpy
import subprocess
import sys
import unittest
from unittest.mock import patch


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
        for selector in ("all", "infra", "nvim", "rust", "ledger", "contracts"):
            self.assertIn(selector, result.stdout)

    def test_invalid_selector_or_misplaced_feature_fails(self):
        for args in (("unknown",), ("infra", "A01")):
            with self.subTest(args=args):
                result = run(*args)
                self.assertEqual(result.returncode, 2)
                self.assertIn("usage:", result.stderr)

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


if __name__ == "__main__":
    unittest.main()
