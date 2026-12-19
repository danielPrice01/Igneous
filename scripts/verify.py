"""Offline verification; run with --help for selectors."""
import argparse
from io import BytesIO
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
from zipfile import ZipFile


ROOT = Path(__file__).resolve().parents[1]
CHECKS = ("infra", "contracts", "nvim", "rust", "lua", "editor", "backend", "parity", "tags", "graph", "follow", "completion", "picker", "library", "tui")
OWNER_TESTS = {
    "navigation": "owner_navigation.lua",
    "editing": "owner_editing.lua",
    "presentation": "owner_presentation.lua",
    "combined": "owner_combined.lua",
    "picker": "../phase4/picker.lua",
}
RUST_TESTS = {
    "B01": ("workspace",),
    "B02": ("frontmatter", "metadata"),
    "B03": ("labels", "tag_edits"),
    "B04": ("labels",),
    "B05": ("index",),
    "B06": ("watch",),
    "B07": ("cli",),
    "B08": ("labels",),
    "B09": ("cli",),
    "B10": ("metadata_sort",),
    "C01": ("graph",),
    "C04": ("graph",),
    "C05": ("links",),
    "C06": ("links",),
    "C08": ("graph",),
    "C09": ("related",),
    "C10": ("cli",),
    "E07": ("cli",),
    "D01": ("search",),
    "D02": ("grep",),
    "D03": ("labels",),
    "D04": ("query",),
    "D05": ("links",),
    "D06": ("links",),
    "D07": ("links",),
    "C11": ("cli",),
    "C12": ("cli",),
    "C13": ("cli",),
    "F07": ("cli",),
    "D11": ("cli",),
    "D12": ("cli",),
    "E05": ("cli",),
    "E06": ("cli",),
    "E08": ("cli",),
    "E01": ("cli",),
    "E02": ("cli",),
    "E03": ("cli",),
    "F01": ("cli",),
    "G02": ("protocol",),
    "G04": ("cli",),
    "G05": ("cli",),
    "G06": ("cli",),
}
EDITOR_TESTS = {
    "G01": "phase1/lifecycle.lua",
    "A01": "phase1/render.lua",
    "A02": "phase1/presentation.lua",
    "G03": "phase1/compatibility.lua",
    "A03": "phase5/math.lua",
    "A04": "phase5/tables.lua",
    "A05": "phase5/fenced_code.lua",
    "A06": "phase5/heading_folds.lua",
    "A07": "phase6/checkbox.lua",
    "A09": "phase6/toc.lua",
    "A10": "phase6/mermaid.lua",
}


def check(*args, cwd=ROOT, env=None, capture=False):
    ci = os.environ.get("GITHUB_ACTIONS") == "true"
    result = subprocess.run(
        args, cwd=cwd, env=env, check=True, timeout=120,
        stdout=subprocess.PIPE if capture or ci else None,
        stderr=subprocess.STDOUT if ci and not capture else None,
        encoding="utf-8", errors="replace",
    )
    if ci and not capture and result.stdout:
        print(result.stdout, end="", flush=True)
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


def nvim_environment(directory):
    env = os.environ.copy()
    for name in ("VIM", "VIMRUNTIME", "VIMINIT", "EXINIT", "LUA_PATH", "LUA_CPATH",
                 "NVIM", "NVIM_APPNAME"):
        env.pop(name, None)
    for name in ("CONFIG", "DATA", "STATE", "CACHE"):
        env[f"XDG_{name}_HOME"] = str(directory / name)
    for name in ("CONFIG", "DATA"):
        env[f"XDG_{name}_DIRS"] = str(directory / f"system-{name}")
    return env


def headless(test, directory, *arguments, env=None):
    check("nvim", "--headless", "-u", "NONE", "-i", "NONE", "-n", "--noplugin",
          "-l", test, *arguments, cwd=directory, env=env or nvim_environment(directory))


def headless_insert(test, directory, *arguments):
    env = nvim_environment(directory)
    env["IGNEOUS_TEST_ARGS"] = json.dumps([str(arg) for arg in arguments])
    env["IGNEOUS_TEST_SCRIPT"] = str(test)
    # Startup -l can exit without returning from a synchronous feedkeys()
    # Insert session on EOF. Execute in command-line mode and report errors.
    check("nvim", "--headless", "-u", "NONE", "-i", "NONE", "-n", "--noplugin",
          "-c", "lua arg = vim.json.decode(vim.env.IGNEOUS_TEST_ARGS); "
          "local ok, err = xpcall(dofile, debug.traceback, vim.env.IGNEOUS_TEST_SCRIPT); "
          "if not ok then io.stderr:write(err .. '\\n'); vim.cmd('cquit') end",
          "-c", "qa!", cwd=directory, env=env)


def build_backend(directory):
    target = directory / "target"
    env = {**os.environ, "CARGO_NET_OFFLINE": "true", "CARGO_TARGET_DIR": str(target)}
    check("cargo", "build", "--offline", "--locked", "-p", "igneous-backend", env=env)
    executable = target / "debug" / ("igneous-backend.exe" if os.name == "nt" else "igneous-backend")
    return executable, env


def run_owner(directory, profile):
    source = Path(os.environ.get("IGNEOUS_OWNER_REPOS", ""))
    if not source.is_absolute() or not source.is_dir():
        raise ValueError("set IGNEOUS_OWNER_REPOS to the absolute directory containing the pinned Git repositories")

    suite = ROOT / "tests/phase1"
    pins = json.loads((suite / "owner-pins.json").read_text(encoding="utf-8"))
    pack = directory / "plugin pack"
    for name, (_, revision) in pins.items():
        # Export the pinned Git objects, never uncommitted files or live config.
        archive = subprocess.run(
            ["git", "-C", source / name, "archive", "--format=zip", revision],
            check=True, stdout=subprocess.PIPE, timeout=120,
        )
        with ZipFile(BytesIO(archive.stdout)) as files:
            files.extractall(pack / name)

    profiles = [profile] if profile else OWNER_TESTS
    backend = build_backend(directory)[0] if {"navigation", "picker"}.intersection(profiles) else None
    for name in profiles:
        orders = [("owner-first",), ("igneous-first",)] if name in {"combined", "picker"} else [()]
        if name == "combined":
            orders.insert(0, ("baseline",))
        for arguments in orders:
            with tempfile.TemporaryDirectory(prefix=f"{name} ", dir=directory) as fixture:
                working = Path(fixture)
                env = nvim_environment(working)
                home = working / "home"
                home.mkdir()
                env["HOME"] = env["USERPROFILE"] = str(home)
                env["IGNEOUS_OWNER_PLUGINS"] = str(pack)
                if name == "navigation":
                    env["IGNEOUS_TEST_BACKEND"] = str(backend)
                if name == "picker":
                    headless(suite / OWNER_TESTS[name], working, ROOT, backend, *arguments, env=env)
                    continue
                headless(suite / OWNER_TESTS[name], working, *arguments, env=env)


def check_lua(directory):
    paths = (
        "lua", "plugin", "tests/probes/nvim.lua", "tests/phase1", "tests/phase2",
        "tests/phase3", "tests/phase4", "tests/phase5", "tests/phase6",
    )
    runtime = Path(os.environ.get("IGNEOUS_NVIM_RUNTIME", ""))
    if not runtime.is_absolute() or not (runtime / "lua/vim/_meta/api.lua").is_file():
        raise ValueError("set IGNEOUS_NVIM_RUNTIME to the Neovim 0.10.0 runtime directory")

    version("stylua", r"stylua (\d+\.\d+\.\d+)", (2, 3, 1), "2.3.1")
    check("stylua", "--config-path", ".stylua.toml", "--check", "--verify", *paths)
    version("luacheck", r"Luacheck: (\d+\.\d+\.\d+)", (1, 2, 0), "1.2.0")
    check("luacheck", "--config", ".luacheckrc", "--no-default-config", "--no-cache", *paths)
    version("lua-language-server", r"(\d+\.\d+\.\d+)", (3, 15, 0), "3.15.0")
    check("lua-language-server", f"--check={ROOT}", f"--configpath={ROOT / '.luarc.json'}",
          f"--logpath={directory / 'logs'}", f"--metapath={directory / 'meta'}",
          "--checklevel=Warning")


def run(selector, directory, feature):
    if selector == "infra":
        check(sys.executable, "-I", ROOT / "tests/test_verify.py")
        check(sys.executable, "-I", ROOT / "tests/test_packaging.py")
    elif selector == "contracts":
        check(sys.executable, "-I", ROOT / "tests/test_contract_examples.py")
    elif selector == "library":
        backend, env = build_backend(directory)
        check("cargo", "build", "--offline", "--locked", "-p", "igneous", env=env)
        cli = backend.with_name("igneous.exe" if os.name == "nt" else "igneous")
        headless(ROOT / "tests/phase6/library.lua", directory, ROOT, backend, cli,
                 *([feature] if feature else []))
    elif selector == "editor":
        tests = [EDITOR_TESTS[feature]] if feature else list(EDITOR_TESTS.values())
        for test in tests:
            with tempfile.TemporaryDirectory(prefix="editor ", dir=directory) as fixture:
                path = ROOT / "tests" / test
                headless(path, Path(fixture))
                if test == EDITOR_TESTS["G03"]:
                    headless(path, Path(fixture), "ui")
    elif selector == "lua":
        check_lua(directory)
    elif selector == "owner":
        run_owner(directory, feature)
    elif selector == "nvim":
        version("nvim", r"NVIM v(\d+\.\d+\.\d+).*", (0, 10, 0), os.getenv("VERIFY_NVIM"))
        headless(ROOT / "tests/probes/nvim.lua", directory)
    elif selector in ("backend", "parity", "graph", "follow", "completion", "picker"):
        executable, env = build_backend(directory)
        if selector == "parity":
            env["IGNEOUS_TEST_BACKEND"] = str(executable)
            check("cargo", "test", "--offline", "--locked", "-p", "igneous", "--test", "workspace_parity", "--", "--ignored", env=env)
            return
        workspace = directory / "notes"
        workspace.mkdir()
        if selector == "picker":
            if not feature:
                headless(ROOT / "tests/phase4/picker.lua", workspace, ROOT, executable)
            with tempfile.TemporaryDirectory(dir=directory) as preview:
                headless(ROOT / "tests/phase6/preview.lua", Path(preview), ROOT, executable)
            return
        if selector == "follow":
            headless(ROOT / "tests/phase4/follow_link.lua", workspace, ROOT, executable)
            return
        if selector == "completion":
            headless_insert(ROOT / "tests/phase4/complete_link.lua", workspace, ROOT, executable)
            return
        if selector == "graph":
            headless(ROOT / "tests/phase3/graph.lua", workspace, ROOT, executable)
            headless(ROOT / "tests/phase3/graph_colors.lua", workspace, ROOT)
            local_workspace = directory / "local notes"
            local_workspace.mkdir()
            headless(ROOT / "tests/phase3/local_graph.lua", local_workspace, ROOT, executable)
            navigation_workspace = directory / "graph navigation"
            navigation_workspace.mkdir()
            headless(ROOT / "tests/phase3/graph_navigation.lua", navigation_workspace, ROOT, executable)
            return
        if feature in (None, "E04", "A08"):
            check("cargo", "build", "--offline", "--locked", "-p", "igneous", env=env)
            cli = executable.with_name("igneous.exe" if os.name == "nt" else "igneous")
            for case, test in (("E04", "pdf"), ("A08", "image")):
                if feature in (None, case):
                    with tempfile.TemporaryDirectory(dir=directory) as notes:
                        headless(ROOT / f"tests/phase6/{test}.lua", Path(notes), ROOT, executable, cli)
            if feature:
                return
        if feature == "B07":
            headless(ROOT / "tests/phase4/workspace_switch.lua", workspace, ROOT, executable)
            return
        headless(ROOT / "tests/phase2/backend.lua", workspace, ROOT, executable)
        live_workspace = directory / "live notes"
        live_workspace.mkdir()
        headless(ROOT / "tests/phase2/live_index.lua", live_workspace, ROOT, executable)
        config_workspace = directory / "configured workspace"
        config_workspace.mkdir()
        headless(ROOT / "tests/phase4/workspace_config.lua", config_workspace, ROOT, executable)
        switch_workspace = directory / "isolated workspaces"
        switch_workspace.mkdir()
        headless(ROOT / "tests/phase4/workspace_switch.lua", switch_workspace, ROOT, executable)
    elif selector in ("tags", "tui"):
        target = directory / "target"
        env = {**os.environ, "CARGO_NET_OFFLINE": "true", "CARGO_TARGET_DIR": str(target)}
        if selector == "tui" and feature:
            check("cargo", "test", "--offline", "--locked", "-p", "igneous-core", "--test", "media", env=env)
            check("cargo", "test", "--offline", "--locked", "-p", "igneous", "--bin", "igneous", "media_", env=env)
            if os.name == "posix":
                check("cargo", "build", "--offline", "--locked", "-p", "igneous", env=env)
                check(sys.executable, "-I", ROOT / "tests/phase3/tui_terminal.py", target / "debug/igneous", "--media-only")
            return
        if selector == "tui":
            check("cargo", "test", "--offline", "--locked", "-p", "igneous", "--test", "cli", "tui_", env=env)
            check("cargo", "test", "--offline", "--locked", "-p", "igneous", "--bin", "igneous",
                  "remote_opens_literal_filenames", "--", "--ignored", env=env)
            if os.name != "posix":
                print("Interactive PTY test requires Unix; see Windows console steps in README.md.")
                return
        packages = ["-p", "igneous"]
        if selector == "tui":
            packages.extend(("-p", "igneous-backend"))
        check("cargo", "build", "--offline", "--locked", *packages, env=env)
        executable = target / "debug" / ("igneous.exe" if os.name == "nt" else "igneous")
        if selector == "tui":
            check(sys.executable, "-I", ROOT / "tests/phase3/tui_terminal.py", executable,
                  "--backend", target / "debug" / "igneous-backend")
        else:
            if not feature:
                headless(ROOT / "tests/phase2/tags.lua", directory, executable)
            with tempfile.TemporaryDirectory(dir=directory) as bulk:
                headless(ROOT / "tests/phase6/bulk_tags.lua", Path(bulk), executable)
    elif selector == "rust":
        env = {**os.environ, "CARGO_NET_OFFLINE": "true", "CARGO_TARGET_DIR": str(directory / "target")}
        if feature:
            if feature == "G02":
                check("cargo", "test", "--offline", "--locked", "-p", "igneous-backend", "--test", "protocol", "picker_reuses", env=env)
                return
            targets = [arg for name in RUST_TESTS[feature] for arg in ("--test", name)]
            package = "igneous" if feature in ("C10", "E07", "C11", "C12", "C13", "F07", "B07", "B09", "D11", "D12", "E01", "E02", "E03", "E05", "E06", "E08", "F01", "G04", "G05", "G06") else "igneous-core"
            test_filter = {
                "C10": "weighted_papers", "E07": "weighted_papers",
                "C11": "graph_orphans_", "C12": "graph_neighborhood_",
                "C13": "graph_unresolved_", "F07": "graph_",
                "B07": "same_relative_note_stays_isolated",
                "B09": "templates_",
                "D11": "check_links_",
                "D12": "rename_",
                "E05": "duplicates_",
                "E06": "bibliography_",
                "E08": "bibliography_",
                "E01": "research_template_",
                "E02": "research_status_",
                "E03": "research_provenance_",
                "G05": "skill_",
            }.get(feature)
            case = [test_filter] if test_filter else []
            check("cargo", "test", "--offline", "--locked", "-p", package, *targets, *case, env=env)
            if feature == "D12" and sys.platform in ("linux", "darwin"):
                check("cargo", "test", "--offline", "--locked", "-p", "igneous-core", "--lib", "rename_interruptions", env=env)
            if feature == "D11":
                check("cargo", "test", "--offline", "--locked", "-p", "igneous", "--bin", "igneous", "check_links_output_limits", env=env)
            if feature == "B01":
                check("cargo", "test", "--offline", "--locked", "-p", "igneous-core", "--lib", "workspace::", env=env)
            if feature == "B06":
                check("cargo", "test", "--offline", "--locked", "-p", "igneous-core", "--lib", "watch::", env=env)
            if feature == "B10":
                check("cargo", "test", "--offline", "--locked", "-p", "igneous", "--test", "cli", "metadata_sort_", env=env)
                check("cargo", "test", "--offline", "--locked", "-p", "igneous", "--test", "cli", "skill_inventory_", env=env)
                if os.name == "posix":
                    check(sys.executable, "-I", ROOT / "tests/phase3/tui_terminal.py",
                          directory / "target/debug/igneous", "--metadata-sort-only")
            if feature == "D07":
                check("cargo", "test", "--offline", "--locked", "-p", "igneous-backend", "--test", "protocol", "follow_link", env=env)
            if feature == "D05":
                check("cargo", "test", "--offline", "--locked", "-p", "igneous-backend", "--test", "protocol", "complete_link", env=env)
            if feature == "D06":
                check("cargo", "test", "--offline", "--locked", "-p", "igneous-backend", "--test", "protocol", "complete_heading", env=env)
            if feature == "G06":
                check("cargo", "test", "--offline", "--locked", "-p", "igneous-backend", "--test", "protocol", "configured_backend", env=env)
            search_test = {
                "D01": "fuzzy_search_",
                "D02": "full_text_grep_",
                "D03": "label_search_",
                "D04": "metadata_filters_",
            }.get(feature)
            if search_test:
                check("cargo", "test", "--offline", "--locked", "-p", "igneous", "--test", "cli", search_test, env=env)
            return
        for binary in ("rustc", "cargo"):
            version(binary, rf"{binary} (\d+\.\d+\.\d+).*", (1, 85, 0), os.getenv("VERIFY_RUST"))
        executable = directory / ("probe.exe" if os.name == "nt" else "probe")
        check("rustc", "--edition=2021", "-Dwarnings", ROOT / "tests/probes/rust.rs",
              "-o", executable, cwd=directory)
        check(executable, cwd=directory)
        invalid = subprocess.run([executable, "unexpected"], cwd=directory, timeout=120)
        if invalid.returncode != 2:
            raise ValueError(f"expected usage exit 2, got {invalid.returncode}")
        check("cargo", "fmt", "--all", "--", "--check", env=env)
        check("cargo", "check", "--offline", "--locked", "--workspace", "--all-targets", env=env)
        check("cargo", "clippy", "--offline", "--locked", "--workspace", "--all-targets", "--", "-D", "warnings", env=env)
        check("cargo", "test", "--offline", "--locked", "--workspace", env=env)


def main():
    # Dedicated fixtures supply their own configuration to child processes.
    os.environ.pop("IGNEOUS_CONFIG", None)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("selector", nargs="?", choices=("all", *CHECKS, "owner"), default="all")
    parser.add_argument("feature", nargs="?", help="optional feature ID for backend, editor, library, picker, tags, tui, rust or owner profile")
    args = parser.parse_args()
    if args.feature:
        if args.selector not in {"backend", "editor", "rust", "owner", "picker", "tui", "library", "tags"}:
            parser.error("a second argument is only valid with backend, editor, library, picker, tags, tui, rust or owner")
        if args.selector == "tags" and args.feature != "B11":
            parser.error("no tag test for this feature")
        if args.selector == "library" and args.feature not in {"D08", "D09", "B12"}:
            parser.error(f"no library test for {args.feature}")
        if args.selector == "picker" and args.feature != "D10":
            parser.error(f"no picker test for {args.feature}")
        if args.selector == "tui" and args.feature not in {"F05", "F06"}:
            parser.error(f"no TUI test for {args.feature}")
        if args.selector == "backend" and args.feature not in {"B07", "E04", "A08"}:
            parser.error(f"no backend test for {args.feature}")
        if args.selector == "editor" and args.feature not in EDITOR_TESTS:
            parser.error(f"no editor test for {args.feature}")
        if args.selector == "owner" and args.feature not in OWNER_TESTS:
            parser.error(f"no owner profile for {args.feature}")
        if args.selector == "rust" and args.feature not in RUST_TESTS:
            parser.error(f"no Rust test for {args.feature}")
    failed = False
    for selector in CHECKS if args.selector == "all" else (args.selector,):
        print(f"checking {selector}", flush=True)
        try:
            with tempfile.TemporaryDirectory(prefix="igneous verify ") as tmp:
                run(selector, Path(tmp), args.feature)
        except (OSError, subprocess.SubprocessError, ValueError) as error:
            print(f"{selector}: {error}", file=sys.stderr)
            if os.environ.get("GITHUB_ACTIONS") == "true":
                output = getattr(error, "output", None) or ""
                if isinstance(output, bytes):
                    output = output.decode("utf-8", errors="replace")
                if output:
                    print(output, end="", flush=True)
                message = f"{selector}: {error}\n{output.strip()[-1800:]}"
                escaped = message.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
                print(f"::error::{escaped}", flush=True)
            failed = True
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
