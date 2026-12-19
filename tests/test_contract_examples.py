"""Offline checks on the Phase 0 documentation examples, without running a CLI."""

import json
import re
import unittest
from pathlib import Path


DOCS = Path(__file__).resolve().parents[1] / "docs"


def blocks(document, language):
    return re.findall(rf"^```{language}\n(.*?)^```$", document, re.M | re.S)


class ContractExamples(unittest.TestCase):
    def test_backend_transcript(self):
        document = (DOCS / "backend-protocol.md").read_text(encoding="utf-8")
        transcript, = blocks(document, "jsonl")
        frames = [json.loads(line) for line in transcript.splitlines()]
        self.assertEqual(len(frames), 6)
        requests, replies = frames[::2], frames[1::2]
        self.assertEqual([req["method"] for req in requests],
                         ["initialize", "workspace/refresh", "shutdown"])
        previous_id = 0
        for req, reply in zip(requests, replies):
            self.assertIs(type(req["id"]), int)
            self.assertLess(previous_id, req["id"])
            previous_id = req["id"]
            self.assertIsInstance(req["params"], dict)
            self.assertIs(type(reply["id"]), int)
            self.assertEqual(reply["id"], req["id"], "reply ID must match request")
            self.assertIn("result", reply)
            self.assertNotIn("error", reply)
        self.assertIn(replies[0]["result"]["version"], requests[0]["params"]["versions"])
        count = replies[1]["result"]["documents"]
        self.assertIs(type(count), int)
        self.assertGreaterEqual(count, 0)
        self.assertIsNone(replies[2]["result"])

        cancel, failure = map(json.loads, blocks(document, "json"))
        for frame in [*frames, cancel, failure]:
            self.assertEqual(frame["jsonrpc"], "2.0")
        self.assertEqual(cancel["method"], "$/cancelRequest")
        self.assertNotIn("id", cancel)
        self.assertIs(type(cancel["params"]["id"]), int)
        self.assertIs(type(failure["id"]), int)
        self.assertNotIn("result", failure)
        self.assertIs(type(failure["error"]["code"]), int)
        self.assertIsInstance(failure["error"]["message"], str)

    def test_cli_grammar(self):
        document = (DOCS / "cli-contract.md").read_text(encoding="utf-8")
        grammar, = blocks(document, "text")
        commands = re.findall(r"^\| `([a-z]+(?:-[a-z]+)*)` \|", document, re.M)
        self.assertIn("list", commands)
        self.assertIn("new", commands)
        self.assertIn("tui", commands)
        expected = ["igneous --version", "igneous --help", "igneous COMMAND --help"]
        sort = " [--sort-by FIELD [--descending]]"
        arguments = {"inspect": " PATH", "related": " PATH [--weights L,S,B,C]", "validate": " [PATH]", "search": " QUERY",
                     "grep": " TEXT", "new": " TEMPLATE [--] PATH", "check-links": " [PATH]",
                     "rename-plan": " [--] FROM TO", "rename": " [--] FROM TO", "bibliography": " [--bibtex]", "import-bibtex": " TEXT",
                     "tui": f" [FILTER ...]{sort} [--no-color] [--editor EXE] [--nvim-server ADDR]"}
        for command in commands:
            prefix = "igneous [--workspace DIR]"
            if command not in {"tui", "rename"}:
                prefix += " [--json]"
            suffix = arguments.get(command, "")
            if command in {"list", "search", "grep", "graph"}:
                suffix += " [FILTER ...]"
            if command == "graph":
                suffix += " [--orphans | --center PATH [--depth N] [--limit N]] [--unresolved]"
            if command == "list":
                suffix += sort
            expected.append(f"{prefix} {command}{suffix}")
        self.assertCountEqual(grammar.splitlines(), expected)

    def test_cli_example(self):
        document = (DOCS / "cli-contract.md").read_text(encoding="utf-8")
        example, = blocks(document, "json")
        response = json.loads(example)
        self.assertIs(type(response["schema_version"]), int)
        self.assertEqual(response["schema_version"], 1)
        self.assertIs(response["ok"], True)
        self.assertNotIn("error", response)
        rows = response["data"]["documents"]
        self.assertIsInstance(rows, list)
        self.assertTrue(rows)
        for row in rows:
            self.assertIsInstance(row["path"], str)
            self.assertIsInstance(row["title"], str)
            self.assertIsInstance(row["tags"], list)
            self.assertIn("systems", row["tags"])


if __name__ == "__main__":
    unittest.main()
