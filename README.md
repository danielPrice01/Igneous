# Igneous

Igneous provides mode-aware Markdown rendering in Neovim. It uses the
editor's Tree-sitter parsers and leaves the Markdown source intact. The
shared Rust core also powers the CLI for workspace discovery, label filters,
metadata inspection, validation and explicit creation from templates.

Put the repository on Neovim's `runtimepath` using your plugin manager or
a native package. Rendering activates for ordinary Markdown buffers and
shows source outside Normal mode. Use `:IgneousToggle` for the current
buffer, `:checkhealth igneous` for diagnostics, and `:help igneous-setup`
for optional configuration.

Build the CLI and optional editor backend using Rust 1.85 or newer:

```sh
cargo build --locked -p igneous -p igneous-backend
```

Use `target/debug/igneous --help` (or `target/debug/igneous.exe` on Windows).
With a template configured, use `igneous --workspace notes new meeting "Team notes.md"`
to create a note without replacing an existing file. See
[shared configuration](docs/workspace.md#shared-configuration).
To enable `:IgneousRefresh`, put `igneous-backend` on `PATH` or set the
`backend` option to its executable path. Refresh starts a live index on
demand. `:IgneousTags` edits the current note's labels in one undo step;
it uses `igneous` on `PATH` or the configured `cli` executable.
`:IgneousGraph` uses the backend to show the workspace's directed links
in a read-only split; use `:IgneousGraph ascii` for ASCII arrows and an
optional JSON object to filter by labels.
Use `:IgneousLocalGraph` for the current note or selected graph row and its
one-hop neighbors.
Use `:IgneousGraphOpen` on a graph note or link row to open the note.
Set `graph_open_on_enter = true` to also bind Enter in new graph buffers
when it is unmapped. Close the note split to return to the graph.
Use `:IgneousPick` to select documents, grep matches, labels, backlinks or
related notes with the native picker or optional Telescope extension.
`:IgneousFollowLink` opens a linked note or heading; `:IgneousCompleteLink`
offers opt-in Insert-mode completion for link destinations and headings.

For standalone browsing, run `igneous --workspace notes tui`. Press Tab for
the graph, Enter to preview a note, Esc to return and q to quit.

Run `python3 scripts/verify.py` (`python scripts/verify.py` on Windows) for
the offline checks. See [verification](docs/verification.md) for the required
tool versions, individual selectors and CI matrix.

- [Authoritative project specification](AGENTS.md)
- [Architecture](docs/architecture.md), [workspace contract](docs/workspace.md), [backend protocol](docs/backend-protocol.md),
  [CLI contract](docs/cli-contract.md), [links](docs/links.md) and [note format](docs/metadata.md)
- [Implementation plan](docs/implementation-plan.md), [feature status and ownership](docs/features.md)
  and [Phase 0](docs/phase-0.md) / [Phase 1](docs/phase-1.md) / [Phase 4 evidence](docs/phase-4.md)
- [Editor and terminal compatibility](docs/compatibility.md)
- [Working with notes and the CLI](.opencode/skills/knowledge-management/SKILL.md)
