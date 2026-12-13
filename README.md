# Igneous

Igneous provides mode-aware Markdown rendering in Neovim. It uses the
editor's Tree-sitter parsers and leaves the Markdown source intact. The
shared Rust core and standalone CLI/TUI are planned.

Put the repository on Neovim's `runtimepath` using your plugin manager or
a native package. Rendering activates for ordinary Markdown buffers and
shows source outside Normal mode. Use `:IgneousToggle` for the current
buffer, `:checkhealth igneous` for diagnostics, and `:help igneous-setup`
for optional configuration. If your installer does not generate help tags,
run `:helptags /path/to/Igneous/doc` once.

Run `python3 scripts/verify.py` (`python scripts/verify.py` on Windows) for
the offline checks. See [verification](docs/verification.md) for the required
tool versions, individual selectors and CI matrix.

- [Authoritative project specification](AGENTS.md)
- [Architecture](docs/architecture.md), [backend protocol](docs/backend-protocol.md),
  [CLI proposal](docs/cli-contract.md) and [note format](docs/metadata.md)
- [Implementation plan](docs/implementation-plan.md), [feature status and ownership](docs/features.md)
  and [Phase 0](docs/phase-0.md) / [Phase 1 evidence](docs/phase-1.md)
- [Editor and terminal compatibility](docs/compatibility.md)
- [Working with notes before the CLI exists](.opencode/skills/knowledge-management/SKILL.md)
