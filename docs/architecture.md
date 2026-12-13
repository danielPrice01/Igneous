# Phase 0 architecture proposal

Markdown and attachments are the recovery format. Deleting every index and uninstalling every frontend must leave a usable directory of ordinary files. None of the components below exists in the Phase 0 baseline.

| Boundary | Owns | First consumer |
| --- | --- | --- |
| Neovim Lua plugin | Lazy activation, mode/window lifecycle, Tree-sitter rendering, owned decorations and optional picker integrations | Phase 1 rendering; no subprocess |
| Rust core | Workspace selection, parsing, document identities, indexing, search, link resolution and graph layout | Phase 2 CLI and backend |
| Rust backend | Asynchronous stdio adapter, negotiation, cancellation and per-session workspace state | Lua queries |
| Rust CLI and TUI | Argument and output contracts, terminal lifecycle, browsing and explicit editor handoff | Shell users and external agents |

The CLI links the same core as the backend; it does not discover a running editor, depend on a daemon, or leave one behind. The TUI presents the same query results. Lua uses Neovim's parser for presentation of the **live buffer**. Workspace queries initially describe **saved files**. Neither source substitutes for the other. Rendering must keep working when the backend is unavailable.

## Lifetimes and ownership

1. Loading the plugin registers lazy entry points only. On eligible buffers, attach only enabled features. Present decorations in Normal mode by default; show source in other modes, including Visual. Do not edit text to change presentation. Track per-window display state and restore only options still owned by the plugin.
2. Start a child on the first backend request. Bind each connection to one root after negotiation; switching workspaces must never leak results across roots. Read asynchronously; marshal UI updates to Neovim's event loop and discard callbacks for detached buffers, old sessions or superseded requests.
3. Build the first index in memory. Publish complete snapshots; answer a query from one snapshot. Treat watcher events as hints: reconcile atomic replacements and removals against disk, rescan after event loss and expose explicit refresh. A failed rescan reports an error and leaves the last complete snapshot usable. A CLI invocation scans for itself.
4. On teardown release owned namespaces, mappings, autocmds, timers, watchers and children. An EOF or crash fails pending calls; a later explicit request can start a clean session. Never replay an edit.

Use a canonical root for containment and workspace-relative paths for identities and output. Recheck containment when opening; avoid following symlink entries during traversal by default. Distinguish a missing target, an ambiguous target and a resolved directed link. Keep inferred relationships separate. Pass editor targets as argument vectors; never interpret paths, metadata or note content as commands.

## Integration gates

- Phase 1: verify source bytes, undo, registers, marks and other plugins' decorations survive mode/window changes, toggle and teardown. Check stock Neovim and record actual plugin versions tested.
- Phase 2: compare core, CLI and backend on the same temporary tree, including malformed metadata, a symlink escape, Unicode paths and atomic saves. Exercise crash/restart, partial frames, stale callbacks and cancellation independently of rendering.
- Later: compare graph edges and filter results across frontends; test terminal resize, plain-text fallback and restoration after interruption.

See [backend wire contract](backend-protocol.md), [CLI proposal](cli-contract.md) and [note format](metadata.md). No graphics library, persistent index, network service or new dependency is selected by this design. Version support requires measurements from the project's compatibility tests.
