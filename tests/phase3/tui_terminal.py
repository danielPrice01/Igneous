"""Unix PTY smoke test: python3 tests/phase3/tui_terminal.py /absolute/igneous."""

import argparse
import base64
from contextlib import contextmanager
import errno
import json
import os
from pathlib import Path
import re
import select
import signal
import struct
import subprocess
import tempfile
import time
from urllib.parse import quote

if os.name == "posix":
    import fcntl
    import termios


TIMEOUT = 5
POLL_INTERVAL = 0.05
MAX_OUTPUT = 256 * 1024
CSI = re.compile(rb"\x1b\[[0-?]*[ -/]*[@-~]")
CURSOR = re.compile(rb"\x1b\[\d+;\d+H")
SOURCE = b"01-source.md"
TARGET = b"02-target.md"
SOURCE_LINE = b"Source preview sentinel"
TARGET_LINE = b"Target preview sentinel"
UNSAFE_TITLE = b"\x1b]0;igneous-note-title-sentinel"


def controlling_terminal():
    # The child needs a controlling terminal for resize signals, not just tty fds.
    os.setsid()
    fcntl.ioctl(0, termios.TIOCSCTTY, 0)


class Terminal:
    def __init__(self, master):
        self.master = master
        # macOS revokes the slave descriptor when the controlling session exits.
        self.original_attrs = termios.tcgetattr(master)
        self.output = bytearray()

    def resize(self, rows, columns):
        size = struct.pack("HHHH", rows, columns, 0, 0)
        fcntl.ioctl(self.master, termios.TIOCSWINSZ, size)

    def read(self, timeout):
        ready, _, _ = select.select([self.master], [], [], timeout)
        if not ready:
            return False
        try:
            chunk = os.read(self.master, 8192)
        except OSError as error:
            # Linux may report EIO when a PTY hangs up.
            if error.errno != errno.EIO:
                raise
            return False
        self.output.extend(chunk)
        if len(self.output) > MAX_OUTPUT:
            self.fail("exceeded the PTY output limit")
        if UNSAFE_TITLE in self.output:
            self.fail("preview emitted a raw terminal title escape from a note")
        return bool(chunk)

    def fail(self, reason):
        raise AssertionError(f"{reason}; recent PTY output: {bytes(self.output[-2000:])!r}")

    def expect(self, step, *parts, after=0, pattern=None):
        deadline = time.monotonic() + TIMEOUT
        while True:
            text = CSI.sub(b"", self.output[after:])
            if all(part in text for part in parts) and (
                pattern is None or re.search(pattern, text)
            ):
                return
            status = self.process.poll()
            if status is not None:
                self.read(0)  # Capture errors written just before exit.
                self.fail(f"{step}: TUI exited with status {status}")
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                self.fail(f"{step}: timed out waiting for {parts!r} {pattern or ''!r}")
            self.read(min(remaining, POLL_INTERVAL))

    def checkpoint(self):
        """Exclude pending bytes from the preceding frame before an interaction."""
        deadline = time.monotonic() + TIMEOUT
        while self.read(POLL_INTERVAL):
            if time.monotonic() >= deadline:
                self.fail("timed out waiting for the previous frame to finish")
        return len(self.output)

    def send(self, keys):
        after = self.checkpoint()
        os.write(self.master, keys)
        return after

    def expect_clean_exit(self, keys):
        self.send(keys)
        self.expect_exit(keys, 0)

    def expect_exit(self, action, status):
        deadline = time.monotonic() + TIMEOUT
        while self.process.poll() is None:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                self.fail(f"{action!r} did not exit")
            self.read(min(remaining, POLL_INTERVAL))
        self.checkpoint()
        if self.process.returncode != status:
            self.fail(f"{action!r} exited with status {self.process.returncode}, expected {status}")
        if termios.tcgetattr(self.master) != self.original_attrs:
            self.fail(f"{action!r} did not restore the original terminal attributes")
        if b"\x1b[?1049l" not in self.output:
            self.fail(f"{action!r} did not leave the alternate screen")


@contextmanager
def launch(binary, workspace, *filters, config=None, explicit=None, theme=None, no_color=False, graphics=None):
    master, slave = os.openpty()
    try:
        terminal = Terminal(master)
        terminal.resize(24, 100)
        env = {**os.environ, "TERM": "xterm-256color"}
        env.pop("NO_COLOR", None)
        if graphics is not None:
            for key in ("IGNEOUS_KITTY_TMUX", "TMUX", "KITTY_WINDOW_ID", "NO_COLOR"):
                env.pop(key, None)
            env.update(graphics)
        env.pop("IGNEOUS_CONFIG", None)
        if config is not None:
            env["IGNEOUS_CONFIG"] = str(config)
        env.pop("IGNEOUS_THEME", None)
        if theme is not None:
            env["IGNEOUS_THEME"] = theme
        if no_color:
            env["NO_COLOR"] = "1"
        override = ["--workspace", explicit] if explicit is not None else []
        terminal.process = subprocess.Popen(
            [binary, *override, "tui", *(["--no-color"] if theme is None and graphics is None else []), *filters],
            cwd=workspace,
            env=env,
            stdin=slave,
            stdout=slave,
            stderr=slave,
            preexec_fn=controlling_terminal,
        )
        try:
            yield terminal
        finally:
            if terminal.process.poll() is None:
                terminal.process.kill()
                terminal.process.wait(timeout=TIMEOUT)
    finally:
        os.close(master)
        os.close(slave)


def check_metadata_sort(binary, workspace):
    for name, rank in [("a.md", "1"), ("b.md", "null"), ("c.md", "2"), ("d.md", "2")]:
        (workspace / name).write_text(f"---\npriority: {rank}\ntags: [paper]\n---\n", encoding="utf-8")
    (workspace / "ignored.md").write_text("---\npriority: 9\n---\n", encoding="utf-8")
    with launch(binary, workspace, "--tag-all", "paper", "--sort-by", "priority", "--descending") as terminal:
        terminal.expect("sorted document list uses path ties and missing last", b"Documents (4)",
                        pattern=rb"> c\.md.*d\.md.*a\.md.*b\.md")
        terminal.expect("graph keeps path order and selection", b"Graph (4 notes, 0 links)",
                        after=terminal.send(b"\t"), pattern=rb"a\.md.*b\.md.*> c\.md.*d\.md")
        terminal.expect("return to sorted list keeps selection", b"Documents (4)",
                        after=terminal.send(b"\t"), pattern=rb"> c\.md.*d\.md.*a\.md.*b\.md")
        terminal.expect_clean_exit(b"q")


def check_theme(binary, workspace):
    for theme, disabled, flag, expected in [
        ("light", False, [], range(1, 7)),
        ("dark", False, [], range(9, 15)),
        ("unknown", False, [], range(9, 15)),
        ("light", True, [], None),
        ("light", False, ["--no-color"], None),
    ]:
        with launch(binary, workspace, *flag, theme=theme, no_color=disabled) as terminal:
            terminal.expect("theme start", b"Documents")
            start = terminal.send(b"\t")
            terminal.expect("theme graph", b"[paper]", after=start)
            colors = re.findall(rb"\x1b\[38;5;(\d+)m", terminal.output[start:])
            if expected is None:
                assert not colors, colors
            else:
                assert colors and all(int(c) in expected for c in colors), (theme, colors)
            terminal.expect_clean_exit(b"q")


def check_browsing(binary, workspace):
    with launch(binary, workspace) as terminal:
        terminal.expect("initial document list", b"Documents", SOURCE, TARGET)
        if termios.tcgetattr(terminal.master)[3] & (termios.ICANON | termios.ECHO):
            terminal.fail("TUI did not disable canonical input and echo")

        # Match the outgoing edge to its target without depending on screen rows.
        edge = rb"->[^\r\n]*" + re.escape(TARGET)
        terminal.expect("graph", b"Graph", after=terminal.send(b"\t"), pattern=edge)
        grouped = rb"  " + re.escape(TARGET) + rb" \[archived\]> " + re.escape(SOURCE) + rb" \[paper\]"
        terminal.expect("grouped graph preserves selection and edge", b"Graph by label",
                        after=terminal.send(b"g"), pattern=grouped + rb".*" + edge)
        terminal.expect("ungrouped graph", b"Graph (", after=terminal.send(b"g"), pattern=edge)
        terminal.expect("label legend", b"Label legend", b"archived (1)", b"paper (1)",
                        after=terminal.send(b"?"))
        terminal.expect("return from legend", b"Graph (", after=terminal.send(b"\x1b"), pattern=edge)

        terminal.expect("matrix initial cell", b"Matrix", b"From: " + SOURCE,
                        b"To: " + SOURCE, b"Link: no", after=terminal.send(b"m"))
        terminal.expect("matrix directed cell", b"To: " + TARGET, b"Link: yes",
                        after=terminal.send(b"l"))
        terminal.expect("matrix zoom changes cell width", b"[  x]", after=terminal.send(b"+"))
        after = terminal.checkpoint()
        terminal.resize(4, 24)
        terminal.expect("tiny matrix redraw", b"Terminal too small", after=after)
        after = terminal.checkpoint()
        terminal.resize(24, 100)
        terminal.expect("matrix focus survives resize", b"To: " + TARGET, b"[  x]", after=after)
        terminal.expect("matrix target preview", b"Preview:", TARGET_LINE, after=terminal.send(b"\r"))
        terminal.expect("return from matrix preview", b"Matrix", after=terminal.send(b"\x1b"))
        terminal.expect("return from matrix", b"Graph (", after=terminal.send(b"\x1b"), pattern=edge)

        terminal.expect("local scope", b"Local graph: " + SOURCE,
                        after=terminal.send(b"d"), pattern=edge)
        terminal.expect("clear local scope", b"Graph (2 notes, 1 links)", after=terminal.send(b"x"))
        terminal.send(b"j")
        terminal.expect("label scope cuts incident edges", b"Graph tag: archived (1 notes, 0 links)",
                        after=terminal.send(b"f"))
        terminal.expect("clear label scope", b"Graph (2 notes, 1 links)", after=terminal.send(b"x"))
        terminal.send(b"k")
        terminal.expect("source preview", b"Preview:", SOURCE_LINE, after=terminal.send(b"\r"))
        # Read until the next frame: a lone Escape may need the TUI's input timeout.
        terminal.expect("return to graph", b"Graph", after=terminal.send(b"\x1b"), pattern=edge)
        terminal.expect("return to documents", b"Documents", after=terminal.send(b"\t"))

        for key, line in (
            (b"\x1b[B", TARGET_LINE),
            (b"k", SOURCE_LINE),
            (b"j", TARGET_LINE),
            (b"\x1b[A", SOURCE_LINE),
        ):
            terminal.send(key)
            terminal.expect("selected preview", b"Preview:", line, after=terminal.send(b"\r"))
            terminal.expect("return to documents", b"Documents", after=terminal.send(b"\x1b"))

        after = terminal.checkpoint()
        terminal.resize(4, 24)
        terminal.expect("small-terminal redraw", b"Terminal too small", after=after)
        after = terminal.checkpoint()
        terminal.resize(24, 100)
        terminal.expect("restored-size redraw", b"Documents", SOURCE, TARGET, after=after)
        terminal.expect_clean_exit(b"q")

    with launch(binary, workspace) as terminal:
        terminal.expect("initial document list before Ctrl-C", b"Documents", SOURCE, TARGET)
        terminal.expect_clean_exit(b"\x03")

    for signum in (signal.SIGTERM, signal.SIGINT):
        with launch(binary, workspace) as terminal:
            terminal.expect("initial document list before signal", b"Documents", SOURCE, TARGET)
            terminal.process.send_signal(signum)
            terminal.expect_exit(signum.name, -signum)

    with launch(binary, workspace, "--tag-all", "paper", "--exclude-tag", "archived") as terminal:
        terminal.expect("filtered document list", b"Documents (1)", SOURCE)
        terminal.expect(
            "filtered graph retains the isolated source",
            b"Graph (1 notes, 0 links)",
            after=terminal.send(b"\t"),
        )
        terminal.expect_clean_exit(b"q")


def check_parity(binary, backend, workspace, expected):
    with launch(binary, workspace) as terminal:
        terminal.expect("initial document list", b"Documents")
        after = terminal.send(b"\t")
        for source in expected["nodes"] or [None]:
            terminal.expect("complete graph frame", b"Tab list", after=after)
            terminal.checkpoint()
            rows = [
                CSI.sub(b"", row).decode()
                for row in CURSOR.split(terminal.output[after:].split(b"\x1b[2J")[-1])
            ]
            assert rows[-1].startswith("Tab list"), rows
            node_rows = [
                f"{'>' if path == source else ' '} {path}" for path in expected["nodes"]
            ] or ["(no notes)"]
            targets = [edge["to"] for edge in expected["edges"] if edge["from"] == source]
            assert rows[:-1] == [
                "",
                f"Graph ({len(expected['nodes'])} notes, {len(expected['edges'])} links)",
                *node_rows,
                f"Outgoing links ({len(targets)})",
                *(f"  -> {target}" for target in targets),
            ], rows
            if source and source != expected["nodes"][-1]:
                after = terminal.send(b"j")
        terminal.expect_clean_exit(b"q")

    if backend:
        script = Path(__file__).with_name("graph_parity.lua").resolve()
        subprocess.run(
            [
                "nvim", "--headless", "-u", "NONE", "-i", "NONE", "-n", "--noplugin",
                "-l", str(script), str(script.parents[2]), str(backend), json.dumps(expected),
            ],
            cwd=workspace,
            check=True,
            timeout=TIMEOUT * 3,
        )


def check_handoff(binary, workspace):
    target = "02 note # % 'literal'.md"
    (workspace / SOURCE.decode()).write_text(
        f"[Heading]({quote(target)}#details)\n", encoding="utf-8"
    )
    (workspace / target).write_text("# Title\n\nText\n\n## Details\n", encoding="utf-8")
    editor = workspace / "editor spy"
    record = workspace / "editor-arguments.json"
    editor.write_text(
        "#!/usr/bin/env python3\n"
        "import json, pathlib, sys, termios\n"
        "pathlib.Path('editor-arguments.json').write_text("
        "json.dumps([sys.argv[1:], termios.tcgetattr(0)[3] & termios.ICANON != 0]))\n",
        encoding="utf-8",
    )
    editor.chmod(0o755)
    with launch(binary, workspace, "--editor", str(editor)) as terminal:
        terminal.expect("handoff document list", b"Documents", SOURCE)
        terminal.expect("return from note handoff", b"Documents", after=terminal.send(b"o"))
        args, restored = json.loads(record.read_text(encoding="utf-8"))
        assert args == ["--", str((workspace / SOURCE.decode()).resolve())] and restored

        terminal.expect("handoff graph", b"Graph", after=terminal.send(b"\t"))
        terminal.expect("return from heading handoff", b"Graph", after=terminal.send(b"O"))
        args, restored = json.loads(record.read_text(encoding="utf-8"))
        assert args == ["+5", "--", str((workspace / target).resolve())] and restored

        terminal.expect("handoff matrix", b"Matrix", after=terminal.send(b"m"))
        terminal.expect("selected matrix edge", b"To: " + target.encode(), b"Link: yes",
                        after=terminal.send(b"l"))
        terminal.expect("return from matrix edge handoff", b"Matrix", b"To: " + target.encode(),
                        after=terminal.send(b"O"))
        args, restored = json.loads(record.read_text(encoding="utf-8"))
        assert args == ["+5", "--", str((workspace / target).resolve())] and restored
        terminal.expect("back to graph after matrix handoff", b"Graph", after=terminal.send(b"\x1b"))

        (workspace / target).write_text("# Title\n\nNew line\nText\n\n## Details\n", encoding="utf-8")
        terminal.expect("updated heading handoff", b"Graph", after=terminal.send(b"O"))
        args, restored = json.loads(record.read_text(encoding="utf-8"))
        assert args == ["+6", "--", str((workspace / target).resolve())] and restored

        (workspace / SOURCE.decode()).write_text("# Link removed externally\n", encoding="utf-8")
        record.unlink()
        terminal.expect("stale link is refused", b"link changed or no longer resolves", after=terminal.send(b"O"))
        assert not record.exists()
        terminal.expect_clean_exit(b"q")

    (workspace / SOURCE.decode()).write_text(
        f"[Details]({quote(target)}#details) [Title]({quote(target)}#title)\n", encoding="utf-8"
    )
    with launch(binary, workspace, "--editor", str(editor)) as terminal:
        terminal.expect("ambiguous handoff list", b"Documents")
        terminal.expect("ambiguous handoff graph", b"Graph", after=terminal.send(b"\t"))
        terminal.expect("ambiguous handoff blocked", b"multiple destinations", after=terminal.send(b"O"))
        assert not record.exists()
        terminal.expect_clean_exit(b"q")

    with launch(binary, workspace, "--editor", str(workspace / "missing editor")) as terminal:
        terminal.expect("missing editor list", b"Documents")
        terminal.expect("missing editor error", b"Could not start editor", after=terminal.send(b"o"))
        terminal.expect_clean_exit(b"q")


def check_configured_workspace(binary, workspace):
    workspace.mkdir()
    (workspace / ".igneous").mkdir()
    (workspace / "configured").mkdir()
    (workspace / "explicit").mkdir()
    (workspace / "vault.md").write_text("# Vault", encoding="utf-8")
    (workspace / "configured/selected.md").write_text("# Configured", encoding="utf-8")
    (workspace / "configured/hidden.md").write_text("# Excluded", encoding="utf-8")
    (workspace / "explicit/override.md").write_text("# Explicit", encoding="utf-8")
    config = workspace / "user config.yaml"
    text = "workspace: configured\nexclude: [hidden.md]\n"
    config.write_text(text, encoding="utf-8")
    with launch(binary, workspace, config=config) as terminal:
        terminal.expect("configured TUI workspace", b"Documents (1)", b"selected.md")
        terminal.expect_clean_exit(b"q")
    with launch(binary, workspace, config=config, explicit="explicit") as terminal:
        terminal.expect("explicit TUI workspace", b"Documents (1)", b"override.md")
        terminal.expect_clean_exit(b"q")
    assert config.read_text(encoding="utf-8") == text


def check_media(binary, workspace):
    data = b"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgYGAAAAAEAAH2FzhVAAAAAElFTkSuQmCC"
    (workspace / "test.png").write_bytes(base64.b64decode(data))
    (workspace / "a.md").write_text(
        "# Heading\n\n```lua\nprint(1)\n```\n\n$x^2$\n\n| H |\n|---|\n| C |\n\n![img](test.png)\n",
        encoding="utf-8",
    )
    for env, prefix in [
        ({}, None),
        ({"TERM": "xterm-kitty"}, b"\x1b_Ga=T"),
        ({"TMUX": "test", "TERM": "xterm-kitty"}, None),
        ({"TMUX": "test", "IGNEOUS_KITTY_TMUX": "1"}, b"\x1bPtmux;\x1b\x1b_Ga=T"),
    ]:
        with launch(binary, workspace, graphics=env) as term:
            term.expect("list", b"a.md")
            term.expect("preview", b"# Heading", after=term.send(b"\r"))
            term.expect("reader", b"Reader:", b"> Heading", b"| print(1)", b"= x^2", b": | C |", after=term.send(b"r"))
            start = term.send(b"i")
            if prefix:
                term.expect("graphics", prefix, data, after=start)
                after = term.checkpoint()
                term.resize(4, 16)
                term.expect("resize cleanup", b"a=d,d=I", b"Terminal too", after=after)
            else:
                term.expect("fallback", b"test.png", b"text only", after=start)
                assert b"\x1b_G" not in term.output
            term.expect_clean_exit(b"q")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="absolute path to the igneous binary")
    parser.add_argument("--backend", type=Path, help="also compare the real Neovim graph in both arrow modes")
    parser.add_argument("--media-only", action="store_true", help="only test reader and image preview")
    parser.add_argument("--metadata-sort-only", action="store_true", help="only test document list sorting")
    args = parser.parse_args()
    if os.name != "posix":
        parser.exit(0, "TUI PTY smoke test requires Unix; skipping.\n")
    if not (
        args.binary.is_absolute() and args.binary.is_file() and os.access(args.binary, os.X_OK)
    ):
        parser.error("binary must be an absolute path to an existing executable")
    if args.backend and not (
        args.backend.is_absolute() and args.backend.is_file() and os.access(args.backend, os.X_OK)
    ):
        parser.error("--backend must be an absolute path to an existing executable")

    if not args.metadata_sort_only:
        with tempfile.TemporaryDirectory(prefix="igneous-media-") as media:
            check_media(args.binary, Path(media))
        if args.media_only:
            return
    with tempfile.TemporaryDirectory(prefix="igneous-tui-sort-") as directory:
        sort_workspace = Path(directory)
        (sort_workspace / ".igneous").mkdir()
        check_metadata_sort(args.binary, sort_workspace)
    if args.metadata_sort_only:
        print("TUI metadata sorting test passed")
        return

    with tempfile.TemporaryDirectory(prefix="igneous-tui-") as directory:
        workspace = Path(directory)
        (workspace / ".igneous").mkdir()
        source = (
            b"---\ntags: [paper]\n---\n# Source\n\n[Target](02-target.md)\n"
            + UNSAFE_TITLE + b"\x07\n" + SOURCE_LINE + b"\n"
        )
        target = b"---\ntags: [paper, archived]\n---\n# Target\n\n" + TARGET_LINE + b"\n"
        source_path = workspace / SOURCE.decode()
        target_path = workspace / TARGET.decode()
        source_path.write_bytes(source)
        target_path.write_bytes(target)
        check_theme(args.binary, workspace)
        check_browsing(args.binary, workspace)
        assert source_path.read_bytes() == source and target_path.read_bytes() == target

        graph_workspace = workspace / "graph"
        graph_workspace.mkdir()
        (graph_workspace / ".igneous").mkdir()
        check_parity(args.binary, args.backend, graph_workspace, {"nodes": [], "edges": []})
        for name, text in {
            "a.md": "[b](b.md) [again](b.md) [missing](missing.md)",
            "b.md": "[a](a.md) [self](b.md)",
            "isolated note.md": "# Isolated",
        }.items():
            (graph_workspace / name).write_text(text, encoding="utf-8")
        check_parity(
            args.binary, args.backend, graph_workspace,
            {
                "nodes": ["a.md", "b.md", "isolated note.md"],
                "edges": [
                    {"from": "a.md", "to": "b.md"},
                    {"from": "b.md", "to": "a.md"},
                    {"from": "b.md", "to": "b.md"},
                ],
            },
        )
        handoff_workspace = workspace / "handoff workspace"
        handoff_workspace.mkdir()
        (handoff_workspace / ".igneous").mkdir()
        check_handoff(args.binary, handoff_workspace)
        check_configured_workspace(args.binary, workspace / "configuration")
    print("TUI terminal smoke test passed")


if __name__ == "__main__":
    main()
