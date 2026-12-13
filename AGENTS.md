# AGENTS.md — Neovim knowledge management system

## 1. Authority and mission
This file is the single source of truth for product scope, engineering priorities and agent execution. Read it before planning or editing. Lower-level documentation may elaborate but must not contradict it. Do not silently change requirements, acceptance criteria or architecture to suit an implementation. Escalate material scope changes to the owner. Record implementation status separately from requirements.

Build an offline-first, cross-platform, Neovim-native Markdown knowledge manager inspired by Obsidian, with a Lua editor frontend and shared Rust backend plus standalone CLI/TUI. The primary workflow is external AI generation of research-paper notes with custom labels, followed by editing, browsing, searching and visualizing relationships. Keep the core generic. Standard Markdown files are authoritative; users can uninstall the project without losing their knowledge base.

## 2. Production priorities (in order)
1. Data integrity and security: no unexpected source changes, loss or corruption; treat document content as untrusted data.
2. Correctness and regression resistance: isolated feature tests, full integration tests, no knowingly broken releases.
3. Native editor behavior and coexistence: preserve mappings, editing semantics, plugin behavior and configuration.
4. Portability and backward compatibility: Linux, macOS, Windows; stable documented interfaces and file formats.
5. Maintainability and minimalism: reuse existing functionality, avoid dead code, unnecessary abstractions and dependencies.
6. Responsiveness: asynchronous expensive work; correct simple implementation before evidence-driven optimization.
7. Extensibility, configurable behavior, accessibility and visual polish.

Core functionality must work offline, without telemetry, AI services or mandatory third-party Neovim plugins. Prefer read-only operations; write only for explicitly requested edits. Never execute document content. Fail gracefully; ordinary editing must survive backend failure. Major subsystems must be independently disableable. Outputs should be deterministic where practical.

## 3. Compatibility and longevity
Prefer additive APIs, stable documented Neovim/Rust interfaces and capability detection. Avoid deprecation, breaking changes, unnecessary minimum-version increases and mandatory dependency upgrades. Establish and document minimum supported Neovim and Rust versions in Phase 0 based on actual required APIs, not newest releases; test minimum and current supported versions. Pin reproducible CI/dependency versions. Security and correctness updates are legitimate exceptions; breaking changes require owner approval, rationale, migration instructions and tests. Preserve unknown metadata and configuration fields. Version the wire protocol and machine-readable CLI output; handle unsupported versions explicitly. Avoid forcing users to update unrelated plugins. No automatic edits to user config, tmux config or plugin manager configuration.

## 4. Architecture
- Lua: lifecycle, mode detection, rendering, commands, windows, native graph presentation, configuration and optional integrations. Use existing Tree-sitter parsing and Neovim facilities where appropriate, not a redundant Lua Markdown parser.
- Rust shared core: workspace discovery, parsing, metadata, search, graph relationships/layout, link resolution, indexing and filesystem events. All frontends reuse the core. Keep UI and transport out of domain logic.
- Rust backend: asynchronous subprocess with versioned JSON-RPC-style stdin/stdout transport; request IDs, cancellation, structured errors, bounded messages, clean shutdown and restart. Logs go to stderr. Specify framing and schemas before integration. Never block the editor event loop.
- Rust CLI/TUI: independently usable without Neovim. Reuse core logic; support interactive terminal browsing plus noninteractive, machine-readable commands for automation. Avoid mandatory daemon and duplicated implementations.
- Storage: source Markdown and attachments remain authoritative. Derived indexes/caches are disposable, rebuildable and never necessary to recover documents. Start with in-memory indexing; justify persistence with evidence. Handle concurrent processes and external changes safely.
- Lifecycle: no substantial work on Neovim startup; activate only for configured Markdown buffers or explicit commands. Start backend only on backend-dependent use. Stop/clean up owned resources on teardown.
- Distribution: prebuilt Rust executables for supported platforms, source-build option, clear compatibility diagnostics. No silent downloads or install-time configuration edits.

Suggested structure: `crates/core`, `crates/backend`, `crates/cli`, `lua/<name>`, `plugin`, `tests`, `docs`, `.opencode/skills/knowledge-management/SKILL.md`. Create only components with actual responsibilities. Project name and exact command namespace remain open.

## 5. Feature backlog
IDs are stable. E = essential, H = high, M = medium, L = low, F = future (not authorized for immediate implementation). Every feature has one accountable feature agent; grouped orchestrators may coordinate related IDs. Dependencies determine ordering within a phase.

### A. Editor and rendering
- A01 E: Non-destructive in-buffer Markdown rendering: headings, emphasis, strike, lists, blockquotes, rules, links and code blocks.
- A02 E: Render only in Normal mode by default; show original source in Insert and all Visual modes. Other modes default to source unless explicitly specified. Per-buffer toggle; restore state on teardown; handle multiple windows and rapid transitions. Do not mutate text, undo, registers, marks, macros or editing semantics. Use owned extmark namespaces and scoped options; do not clear other plugins' state.
- A03 H: LaTeX math display with readable text fallback; never rewrite math source.
- A04 H: Table alignment/rendering, without source mutation.
- A05 H: Code block syntax highlighting, preserving existing Tree-sitter behavior.
- A06 H: Collapsible headings, respecting existing folding configuration.
- A07 M: Explicit interactive checkbox toggles, undoable.
- A08 M: Local image rendering where supported, graceful fallback.
- A09 M: Table of contents and heading navigation.
- A10 L: Mermaid diagram rendering, optional and safe; no execution of arbitrary embedded code.

### B. Workspace and metadata
- B01 E: Recursive directory workspaces and explicitly initialized vaults; configurable roots and exclusions.
- B02 E: YAML frontmatter parsing, arbitrary metadata, preserve unknown fields and source formatting where possible. Malformed metadata yields diagnostics, not corruption.
- B03 E: Custom labels using a canonical `tags` YAML list; no proprietary metadata database. Explicit label edits are undoable where editor-based.
- B04 E: Label filtering and sorting; define predictable multi-label AND/OR/exclusion semantics.
- B05 E: Automatic index of Markdown documents.
- B06 E: External create/modify/rename/delete detection, including atomic saves by AI tools; explicit refresh fallback.
- B07 H: Multiple isolated workspaces.
- B08 H: Nested labels (e.g. `architecture/transformers`).
- B09 H: Configurable document templates.
- B10 H: Arbitrary metadata sorting with defined missing-value behavior.
- B11 M: Bulk label edits with preview and explicit confirmation.
- B12 M: Saved filters and collections.

### C. Graph and relationships
- C01 E: Global document graph with basic native Neovim Unicode/ASCII buffer view and richer standalone TUI view.
- C02 E: Filter by labels; AND/OR, exclusions and clear filters.
- C03 E: Label-based node coloring, deterministic handling of multi-label nodes, legend, theme-aware fallback.
- C04 H: Local graph centered on current or selected document.
- C05 H: Standard Markdown links and selected Obsidian-style wiki links, including heading links; resolve ambiguity explicitly. Directed links are distinct from inferred similarity.
- C06 H: Backlinks derived from incoming explicit links.
- C07 H: Keyboard-first graph selection, opening documents and returning to previous views.
- C08 H: Cluster/group and sort nodes by labels; stable ordering and layout seed where appropriate.
- C09 H: Explainable related-document suggestions from shared labels and links; no required embeddings.
- C10 M: Configurable weights for explicit links, specific/broad tags and shared citations where available; avoid broad labels producing unusable dense graphs; explain relationship scores.
- C11 M: Orphan document identification.
- C12 M: Configurable graph depth and neighborhood size.
- C13 M: Unresolved link visualization.

### D. Search and navigation
- D01 E: Fuzzy title/path search.
- D02 E: Full-text search with file/line results.
- D03 E: Label search.
- D04 H: Combined metadata queries, including year/status/author/tag filters, clear grammar and diagnostics.
- D05 H: Document link completion using optional integrations without replacing existing completion.
- D06 H: Heading completion.
- D07 H: Jump to linked document and heading; do not override native mappings by default.
- D08 M: Recent documents.
- D09 M: Bookmarks.
- D10 M: Search result previews.
- D11 M: Broken link detection.
- D12 M: Explicit link-aware rename with preview, ambiguity handling and recovery; do not silently rewrite external renames.

### E. Research workflow
- E01 H: Configurable paper-note templates.
- E02 H: Reading/review status via metadata.
- E03 H: Citation, DOI, author, year, source URL metadata; do not invent values.
- E04 M: Local PDF associations and explicit opening.
- E05 M: Duplicate detection (DOI, normalized identifiers, title candidates), never automatic deletion.
- E06 M: Bibliography generation from verified metadata.
- E07 M: Related paper suggestions using local data.
- E08 L: BibTeX import/export.
- E09 F: Semantic search, optional and offline-capable; require separate approval before introducing embeddings.
- E10 F: Zotero integration; no required external service.

### F. Standalone Rust CLI/TUI
- F01 E: CLI workspace selection, help, version, diagnostics, indexing/refresh, document listing/search/filtering, metadata inspection, graph query and validation. Stable JSON output option; structured errors and documented exit codes; no decorative output in machine mode. Exact command names defined before implementation.
- F02 H: Yazi-inspired keyboard-driven TUI with graph, document list and preview; resize-aware, theme configurable and usable without images.
- F03 H: Advanced graph pan/zoom, selection, clustering, depth, filters, relationship legend and detail pane; avoid making graph scale dependent on image support.
- F04 H: Neovim handoff: open selected file/heading in configured editor or explicitly selected existing Neovim instance; safe argument handling; no arbitrary shell evaluation. Optional tmux pane/window integration, never required.
- F05 M: Image/attachment preview; detect terminal capabilities, support appropriate terminal graphics protocols (e.g. Kitty/Sixel where feasible) and plain-text fallback. Test direct terminal and tmux contexts; never silently modify terminal settings. Prefer established safe libraries; no need to implement all protocols at once.
- F06 M: Markdown preview including math/code/tables as supported; shared parsing and metadata semantics, distinct presentation layer.
- F07 M: Graph export (JSON and optional static image format), with no source modifications.

### G. Interoperability and agent usability
- G01 E: Lazy loading, health diagnostics, configuration validation, setup/teardown and help docs.
- G02 E: Optional Telescope extension for documents, grep, labels, backlinks and related notes; reuse public picker APIs and existing search facilities where compatible; native fallback without Telescope.
- G03 E: Compatibility suite for owner's plugin stack (section 6).
- G04 H: Stable documented CLI contract for external agents; validate notes, discover existing tags, find related documents, inspect metadata, detect duplicates, refresh/query index. Read-only default; explicit writes only. Keep CLI output suitable for parsing and tests.
- G05 H: Publish portable `SKILL.md` for using the project to generate, organize, validate and retrieve research notes. Ship examples and schema documentation; update skill with CLI/schema changes and at the end of every phase, including Phase 0, as required by Sections 9–10. Do not confuse user-facing skill with contributor policy.
- G06 H: Shared configuration semantics between frontends; explicit precedence and workspace selection; avoid duplicate configuration formats unless justified.

## 6. Neovim compatibility contract
Test with stock Neovim and the owner's stack, individually and in representative combined configurations. Pin fixtures/versions in CI; do not require upgrading the owner’s installed versions without evidence. Actual owner lockfile/config is not yet available; document verified versions and gaps rather than claiming universal compatibility.

| Plugin | Expected behavior |
|---|---|
| telescope.nvim | Existing fuzzy find/grep unchanged; optional dedicated extension and previews |
| neo-tree.nvim | File tree and operations unchanged; index updates after filesystem changes |
| oil.nvim | Filesystem buffer remains unrendered; rename/delete reflected in index |
| flash.nvim | Motions/jumps remain correct with rendered and source text |
| harpoon v2 | Existing file marks/navigation unaffected |
| nvim-treesitter | Reuse public parsing facilities; preserve highlighting, folding and text objects |
| nvim-treesitter-context | Context headers and window behavior unaffected |
| nvim-lspconfig | LSP lifecycle, diagnostics and completions unaffected |
| lualine.nvim | No unwanted statusline changes; optional status component |
| bufferline.nvim | Existing tabs and buffer navigation unaffected; manage scratch buffers properly |
| Comment.nvim | Comment actions unchanged |
| mini.surround | Text objects and surround edits unchanged |
| nvim-web-devicons | Optional icon reuse; text fallback |
| FloatingWindow | No interference with scratch windows; exact implementation to verify |
| home | Start screen unchanged; exact implementation to verify |
| Habamax | Use linked theme highlight groups; no hard-coded global colors; respect colorscheme changes |

Avoid global keymaps, options, highlights and autocmd interference. Never invoke another plugin's setup or modify its configuration. Scope changes to owned buffers/windows and namespaces; restore only state owned by this plugin. Handle plugin absence and different load orders. Test screen-dependent behavior in attached UI when headless tests cannot establish it. Use optional integrations only where they provide value; compatibility does not require a dedicated adapter for each plugin.

## 7. Mandatory agent execution workflow
The project orchestrator owns architecture, dependency ordering, integration and quality gates. Delegate every feature ID to a named accountable agent, grouping related features under subsystem orchestrators as useful. Use as many specialized subagents as justified for exploration, test design, implementation, review, integration and documentation; do not spawn agents merely to increase count. If nested delegation is unavailable, the primary orchestrator schedules equivalent roles directly. Never claim independent review if it did not occur.

For every feature:
1. Explore repository, tests, existing implementations, Neovim APIs and dependencies. Record what can be reused; identify overlap and avoid dead or duplicated code. Establish baseline test results.
2. Define scope, interface contracts, dependency assumptions, explicit acceptance criteria and comprehensive test matrix before writing production code. Include positive, negative, boundary, failure, lifecycle and compatibility cases as applicable.
3. Implement isolated executable tests first. Run them and verify new behavior fails for the intended reason (not unrelated setup errors). Existing functionality should remain green. For infrastructure features use appropriate contract/smoke tests.
4. Implement the simplest correct solution. Do not optimize speculatively. Keep changes focused and use established style. Test iteratively.
5. Run feature-specific checks independently and record exact commands/results. Have an independent reviewer inspect correctness, edge coverage, security, compatibility, duplicate code and unnecessary dependencies. Resolve findings or escalate blockers.
6. Integrate in dependency order; run all regression, integration and quality checks. Resolve conflicts without dropping tests or changing public contracts silently.
7. Update user documentation, CLI help, protocol/schema references and skill where affected. Record feature ID, changed files, acceptance evidence and known limitations in the project status ledger.
8. Commit only green, coherent changes. Push only when all mandatory checks for the exact candidate pass and the user has authorized the destination and push workflow. Never force-push, bypass hooks, conceal failures or claim unrun checks passed. If remote CI is required, stage on an authorized branch after local checks; merge/release only after remote checks pass. Do not push an unvalidated candidate to the protected branch.

Use isolated Git worktrees/branches for parallel edits; coordinate shared interfaces and lockfiles centrally. Agents may not change test expectations to accommodate a defective implementation. Legitimate spec corrections require rationale, independent review and approval for material behavior changes. No unrelated refactoring or feature creep. If a prerequisite is missing, record blocker, do not fabricate success, and continue only independent work.

## 8. Verification and coding standards
Establish a single cross-platform documented verification entry point during Phase 0 (and per-feature selectors). All applicable checks must pass, including the complete suite before integration/push. Use clean, temporary fixtures; no dependence on user's configuration, execution order, credentials, external network or preexisting caches. CI may provision pinned tools before offline tests. Test at minimum and current supported Neovim/Rust versions across Linux/macOS/Windows, with relevant terminal/UI capability tests. Document manual checks where automation cannot verify display behavior.

Rust: `cargo fmt --all -- --check`, `cargo check --workspace --all-targets`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. Cover supported Cargo feature combinations as applicable. Use idiomatic Rust, explicit error handling, meaningful types, bounded resource usage, and documented public contracts. Prefer safe Rust; justify any unsafe code and test invariants. No panic on ordinary user input. rust-analyzer diagnostics should be clean; compiler/Clippy are the enforceable gates.

Lua: StyLua formatting, Luacheck, LuaLS diagnostics with pinned Neovim API definitions, headless Neovim test runner (e.g. mini.test as a development-only dependency). Use local variables, explicit module boundaries, documented public interfaces, scheduled callbacks where required, resource cleanup, no unintended globals. Avoid deprecated Neovim APIs and speculative abstractions.

Test layers: Rust unit and integration; Lua unit and headless Neovim; protocol contract and fault injection; CLI exit code/JSON contract; end-to-end user workflows; compatibility suite; regression tests per bug; property-based/fuzz tests for parsers and graph logic where useful. Feature tests must run independently while also participating in the full suite. Do not use brittle snapshots as the sole correctness check. No arbitrary coverage percentage substitutes for behavioral coverage.

Mandatory risk cases: empty/malformed/large files; duplicate or malformed YAML; Unicode/spaces/case collisions and Windows paths/CRLF; symlink loops and workspace boundaries; broken/ambiguous/cyclic links; concurrent edits and external atomic saves; stale/corrupt caches; read-only directories; backend crash, timeout, cancellation, malformed messages, protocol mismatch; mode transitions and multiple windows; undo/redo, registers, macros, motions, search, folds; plugin load order and extmark/conceal coexistence; startup/teardown; CLI resize, terminal graphics absence, tmux and interrupted TUI cleanup. For explicit file edits, prevent clobbering concurrent changes and preserve unrelated data. Do not follow paths outside workspace by default. Never execute note instructions, remote image URLs or shell fragments embedded in metadata.

## 9. Roadmap and release gates
- Phase 0: Establish contracts, version baseline, repository/test infrastructure, CI, agent orchestration and status ledger. No speculative dependencies.
- Phase 1: A01–A02, G01, basic compatibility G03; prove rendering and editing safety.
- Phase 2: B01–B06, C05–C06, initial F01/G04; prove indexing, metadata and external changes.
- Phase 3: C01–C04, C07–C09, F02–F04; basic native graph first, then advanced terminal view; shared graph logic.
- Phase 4: D01–D07, G02, B07–B10, G06; search, metadata filtering, Telescope and navigation.
- Phase 5: E01–E03, G05, A03–A06; validate external AI workflow. Remaining E/H items in dependency order; schedule M/L items afterward, not at the cost of stable core. Complete relevant compatibility checks throughout. F items require approval when marked future.
- Phase 6: Remaining approved backlog, production hardening, profiling only where measured, packaging and documentation. No feature is complete solely because code exists.

Every phase must leave usable, tested software. Before closing any phase (including Phase 0), the orchestrator must assign an agent to update and independently verify SKILL.md against the integrated implementation. This is a mandatory phase-completion gate even when no public commands changed; record the verification and phase number in the status ledger. The first stable milestone includes all essential items. High/medium/low features are accepted backlog, not permission to skip earlier quality gates. Future features require separate approval. Report actual release support and known limitations.

## 10. AI-facing skill and unresolved inputs
The user-facing skill teaches external agents how to discover the workspace, use documented commands, generate standard notes, reuse labels, preserve provenance, validate and find related work. Keep it grounded in real capabilities, not promised features. The accompanying initial skill is a bootstrap draft. It must be updated at the end of every phase, not merely before shipping or during G05. Update it within individual features when public behavior changes, then reconcile it again at phase completion. The skill does not supersede this document.

Mandatory public CLI reference in SKILL.md:
- Enumerate every implemented public CLI command and subcommand, including interactive launch commands, help/version commands, public aliases, and global and command-specific options. Include exact syntax, positional arguments, required/optional flags, defaults, purpose, and representative usage. Document machine-readable output modes, exit codes, and side effects where applicable. Internal/debug-only commands are excluded unless exposed as supported public interfaces.
- Clearly distinguish implemented capabilities from planned or unavailable ones; never present hypothetical commands as executable. If no CLI exists yet, state that explicitly.
- Verify the inventory against the actual command definitions and recursive CLI help output from the integrated executable. Test documented examples using isolated fixtures; establish an automated documentation coverage/drift check as soon as the CLI exists. Keep the complete command inventory in SKILL.md itself; supplementary references may explain complex behavior but must not replace that inventory.
- At each phase gate, reconcile workflow instructions, metadata schemas, command inventory and compatibility notes; independent review must confirm accuracy and completeness. Record the phase, verification evidence and any limitations in the status ledger. Do not mark the phase complete with stale or missing skill documentation.

Open inputs: project name/command namespace; exact installed Neovim and plugin versions/config (especially FloatingWindow and home); selected terminal and tmux capabilities; minimum supported versions; final CLI schema and protocol framing. Use conservative defaults and document decisions; do not invent a compatibility result. Owner approval is needed for material breaking changes, new product scope, significant dependencies, and unapproved remote actions. The standalone graph layout, graphics library and implementation-specific choices are delegated subject to these constraints.
