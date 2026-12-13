"""Validate backlog coverage and prerequisite ordering without third-party packages."""

import argparse
import re
from collections import Counter
from graphlib import TopologicalSorter
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
FEATURE = r"[A-G]\d{2}"
EVIDENCE_LINK = r"\[[^\]]+\]\([^)]+\)"


def first_phase(name, row):
    phase = row.get("Phase", "")
    status = row.get("Actual status / evidence", "")
    if row["Priority"] == "F":
        if phase == "Future" and re.fullmatch(r"Unapproved(?:: .+)?", status, re.I):
            return None
        if not re.match(rf"Owner approval:\s*{EVIDENCE_LINK}", status, re.I):
            raise ValueError(f"{name}: future work requires recorded owner approval")
        if phase == "Future":
            return None  # Approved, but no integration wave scheduled yet.
    match = re.fullmatch(r"([0-6])(?:[-–]([0-6]))?", phase)
    if not match or (match[2] and match[2] < match[1]):
        raise ValueError(f"{name}: invalid phase {phase!r}")
    return int(match[1])


def check_phase_closure(header, cells):
    if len(header) != len(cells):
        raise ValueError(f"phase {cells[0]}: incomplete closure row")
    row = dict(zip(header, cells))
    closure = row.get("Closure", "").casefold()
    if closure == "open":
        return
    if closure not in {"closed", "complete", "completed"}:
        raise ValueError(f"phase {cells[0]}: unknown closure status {closure!r}")
    evidence = row.get("Skill update and independent verification", "")
    if (not re.match(rf"Verified by [^:]+:\s*{EVIDENCE_LINK}", evidence, re.I)
            or re.search(r"\bpending\b", evidence, re.I)):
        raise ValueError(f"phase {cells[0]}: missing independent skill verification evidence")


def check(feature=None):
    spec = (ROOT / "AGENTS.md").read_text(encoding="utf-8")
    priorities = dict(re.findall(rf"^- ({FEATURE}) ([EHMLF]):", spec, re.MULTILINE))
    expected = priorities.keys()
    if not expected or (feature is not None and feature not in expected):
        raise ValueError(f"no matching feature in AGENTS.md: {feature}")
    ledger = ROOT / "docs/features.md"
    if not ledger.is_file():
        raise ValueError("missing feature ledger: docs/features.md")
    counts = Counter()
    graph = {}
    phases = {}
    header = []
    for line in ledger.read_text(encoding="utf-8").splitlines():
        if not line.startswith("|"):
            continue
        cells = [cell.strip() for cell in line.strip().strip("|").split("|")]
        if cells[0] in {"ID", "Phase"}:
            header = cells
        elif header[:1] == ["Phase"] and cells[0].isdigit():
            check_phase_closure(header, cells)
        if not re.fullmatch(FEATURE, cells[0]):
            continue
        name = cells[0]
        if len(cells) != len(header) or not all(cells):
            raise ValueError(f"{name}: incomplete ledger row or missing header")
        row = dict(zip(header, cells))
        if row.get("Priority") != priorities.get(name):
            raise ValueError(f"{name}: unknown feature or priority differs from AGENTS.md")
        if row.get("Accountable agent", "").casefold() in {"", "tbd", "—", "unassigned"}:
            raise ValueError(f"{name}: missing accountable agent")
        counts[name] += 1
        phases[name] = first_phase(name, row)
        deps = row.get("Dependencies", "")
        graph[name] = [] if deps in {"—", "P0"} else re.split(r"[,\s]+", deps)
        unknown = set(graph[name]) - expected
        if unknown:
            raise ValueError(f"{name}: unknown dependencies {sorted(unknown)}")
    if counts != Counter(expected):
        raise ValueError(f"missing or repeated IDs: {Counter(expected) - counts}; "
                         f"extra entries: {counts - Counter(expected)}")
    tuple(TopologicalSorter(graph).static_order())
    for name, deps in graph.items():
        if phases[name] is None:
            continue
        for dep in deps:
            if phases[dep] is None:
                raise ValueError(f"{name}: prerequisite {dep} is unscheduled")
            if phases[dep] > phases[name]:
                raise ValueError(f"{name}: prerequisite {dep} starts in a later phase")
    print(f"{feature or len(graph)}: ledger coverage and prerequisite graph verified")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feature", nargs="?")
    try:
        check(parser.parse_args().feature)
    except ValueError as error:  # Includes graphlib.CycleError.
        parser.exit(1, f"{error}\n")
