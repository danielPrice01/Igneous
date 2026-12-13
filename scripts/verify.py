"""Offline Phase 0 verification; run with --help for selectors."""
import argparse
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[1]
CHECKS = ("infra", "contracts", "nvim", "rust", "ledger")


def check(*args, cwd=ROOT, env=None, capture=False):
    result = subprocess.run(args, cwd=cwd, env=env, check=True, timeout=120,
                            stdout=subprocess.PIPE if capture else None, text=True)
    return result.stdout


def version(binary, pattern, minimum, expected):
    first = check(binary, "--version", capture=True).partition("\n")[0]
    print(first, flush=True)
    match = re.fullmatch(pattern, first)
    if not match:
        raise ValueError(f"unexpected version output: {first}")
    actual = match[1]
    if tuple(map(int, actual.split("."))) < minimum or (expected and actual != expected):
        raise ValueError(f"unsupported {binary} version: {actual}; "
                         f"expected {expected or 'at least ' + '.'.join(map(str, minimum))}")


def run(selector, directory, feature):
    if selector == "infra":
        check(sys.executable, "-I", ROOT / "tests/test_verify.py")
    elif selector == "contracts":
        check(sys.executable, "-I", ROOT / "tests/test_contract_examples.py")
    elif selector == "ledger":
        check(sys.executable, "-B", ROOT / "tests/test_ledger.py")
        check(sys.executable, "-B", ROOT / "tests/check_ledger.py", *([feature] if feature else []))
    elif selector == "nvim":
        version("nvim", r"NVIM v(\d+\.\d+\.\d+).*", (0, 10, 0), os.getenv("VERIFY_NVIM"))
        env = os.environ.copy()
        for name in ("VIM", "VIMRUNTIME", "VIMINIT", "EXINIT", "LUA_PATH", "LUA_CPATH"):
            env.pop(name, None)
        for name in ("CONFIG", "DATA", "STATE", "CACHE"):
            env[f"XDG_{name}_HOME"] = str(directory / name)
        for name in ("CONFIG", "DATA"):
            env[f"XDG_{name}_DIRS"] = str(directory / f"system-{name}")
        check("nvim", "--headless", "-u", "NONE", "-i", "NONE", "-n", "--noplugin",
              "-l", ROOT / "tests/probes/nvim.lua", cwd=directory, env=env)
    else:
        for binary in ("rustc", "cargo"):
            version(binary, rf"{binary} (\d+\.\d+\.\d+).*", (1, 61, 0), os.getenv("VERIFY_RUST"))
        executable = directory / ("probe.exe" if os.name == "nt" else "probe")
        check("rustc", "--edition=2021", "-Dwarnings", ROOT / "tests/probes/rust.rs",
              "-o", executable, cwd=directory)
        check(executable, cwd=directory)
        invalid = subprocess.run([executable, "unexpected"], cwd=directory, timeout=120)
        if invalid.returncode != 2:
            raise ValueError(f"expected usage exit 2, got {invalid.returncode}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("selector", nargs="?", choices=("all", *CHECKS), default="all")
    parser.add_argument("feature", nargs="?", help="optional feature ID for the ledger selector")
    args = parser.parse_args()
    if args.feature and args.selector != "ledger":
        parser.error("feature ID is only valid with ledger")
    failed = False
    for selector in CHECKS if args.selector == "all" else (args.selector,):
        print(f"checking {selector}", flush=True)
        try:
            with tempfile.TemporaryDirectory(prefix="igneous verify ") as tmp:
                run(selector, Path(tmp), args.feature)
        except (OSError, subprocess.SubprocessError, ValueError) as error:
            print(f"{selector}: {error}", file=sys.stderr)
            failed = True
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
