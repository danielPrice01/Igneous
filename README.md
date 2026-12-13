# Igneous

Igneous is a planned offline-first Markdown knowledge manager for Neovim,
with a shared Rust core and standalone CLI/TUI. Markdown files remain
authoritative. Phase 0 provides contributor tooling and interface contracts;
there is no installable plugin or public knowledge-management command yet.

Run `python3 scripts/verify.py` (`python scripts/verify.py` on Windows) for
the offline checks. See [verification](docs/verification.md) for the required
tool versions, individual selectors and CI matrix.

- [Authoritative project specification](AGENTS.md)
- [Architecture](docs/architecture.md), [backend protocol](docs/backend-protocol.md),
  [CLI proposal](docs/cli-contract.md) and [note format](docs/metadata.md)
- [Implementation plan](docs/implementation-plan.md), [feature status and ownership](docs/features.md)
  and [Phase 0 evidence](docs/phase-0.md)
- [Editor and terminal compatibility](docs/compatibility.md)
- [Working with notes before the CLI exists](.opencode/skills/knowledge-management/SKILL.md)
