# Feature status ledger

Baseline: `3a90f65`, before integration of parallel Phase 0 work. Requirements remain in `AGENTS.md`; see [implementation order and shared test gates](implementation-plan.md). Each owner is the named accountable agent for that row. The acceptance column describes **planned** checks; “Open” means no implementation, executed tests or independent review recorded here. “Unapproved” means no implementation is authorized. The dependency column names initial prerequisites; for later slices use the phase plan. Outstanding prerequisites block integration, not fixture design.

| ID | Priority | Phase | Accountable agent | Dependencies | Acceptance and planned coverage | Actual status / evidence |
| --- | --- | --- | --- | --- | --- | --- |
| A01 | E | 1 | Renderer | G01 | Render headings, emphasis, strike, lists, quotes, rules, links and fenced code. Compare visible cells and original bytes on nested, incomplete and plain text. | Implemented; [local evidence and size fallback](phase-1.md) |
| A02 | E | 1 | Editor Lifecycle | A01 | Normal-only rendering; all Visual variants, Insert and other modes show source. Toggle buffers across splits and rapid transitions; compare undo, marks, registers, macros, motions and foreign extmarks after teardown. | Implemented; [local headless and screen-cell evidence](phase-1.md) |
| A03 | H | 5 | Renderer | A02 | Show inline/block math and readable fallback; missing renderer and malformed expressions preserve source and editing. | Open |
| A04 | H | 5 | Renderer | A02 | Align tables visually; test escaped pipes, Unicode widths, ragged cells and edit-mode byte equality. | Open |
| A05 | H | 5 | Renderer | A02 | Preserve Tree-sitter fenced-language highlights; test installed/missing parser, malformed fence and teardown with existing highlights. | Open |
| A06 | H | 5 | Editor Lifecycle | A02 | Fold nested headings without replacing user folding; test split-local state, manual folds, disable and teardown. | Open |
| A07 | M | 6 | Editor Actions | A02 | Explicit checkbox toggle edits only target token; test checked/unchecked, plain text, read-only buffer and one-step undo/redo. | Open |
| A08 | M | 6 | Media | A02, B01 | Render allowed local images or fallback. Reject remote/escaping paths, handle missing capability, resize and cleanup. | Open |
| A09 | M | 6 | Navigation | D07 | TOC preserves heading hierarchy and navigates to correct source; test repeated headings, empty document and stale selection. | Open |
| A10 | L | 6 | Media | A02 | Optional Mermaid display with safe text fallback; verify untrusted directives cannot execute code, disabled/unavailable renderer is harmless. | Open |
| B01 | E | 2 | Workspace | P0 | Discover recursive roots and exclusions; explicitly initialize vault. Test nested roots, empty/read-only trees, symlink loops/escapes and Windows paths. | Open |
| B02 | E | 2 | Metadata | P0 | Parse arbitrary YAML fields without changing source; test duplicate keys, malformed/empty/large frontmatter, CRLF and unknown values. | Open |
| B03 | E | 2 | Metadata | B02 | Read/write canonical tags list only on request; preserve unrelated keys/body, handle invalid list, undo editor edits, reject stale writes. | Open |
| B04 | E | 2 | Metadata | B03 | Apply documented AND/OR/exclude and deterministic sorting. Cover conflicting, empty, repeated and missing tags. | Open |
| B05 | E | 2 | Index | B01, B02 | Index eligible Markdown automatically; clean rebuild matches fresh scan on malformed notes, Unicode paths and case collisions. | Open |
| B06 | E | 2 | Index | B05 | Reconcile create/modify/rename/delete and atomic replacement; event bursts and explicit refresh converge to clean scan without rewriting notes. | Open |
| B07 | H | 4 | Workspace | B05, B06, G06 | Switch workspaces without sharing results, watchers or state; test identical relative paths and shutdown of one workspace. | Verified with `backend B07` and `rust B07`, both macOS lanes, pinned owner checks and independent review. Each editor watches one root at a time; old graph views retain their own roots. |
| B08 | H | 4 | Metadata | B04 | Support slash-delimited labels; specify and check parent vs exact match, overlapping prefixes and sort/filter parity. | Verified existing exact labels with `rust B08`, atomic-save core/CLI/backend parity, both macOS lanes, pinned owner checks and independent review. Matching never expands a slash-delimited parent. |
| B09 | H | 4 | Templates | B01, B02, G06 | Render configured document templates only on explicit creation; diagnose missing template, preserve literal untrusted values and refuse clobber. | CLI `new` copies literal templates using exclusive creation; [tests and failure behavior](phase-4.md#feature-evidence). |
| B10 | H | 4 | Metadata | B05 | Sort arbitrary fields deterministically; specify ordering for missing, mixed-type and tied keys and verify across frontends. | Shared metadata order for CLI `list`, TUI and Neovim document pickers; [parity evidence](phase-4.md#feature-evidence). |
| B11 | M | 6 | Metadata | B03, B05 | Preview bulk tag changes; cancel writes nothing, confirm applies shown changes only. Simulate concurrent edit, partial failure and retry. | Open |
| B12 | M | 6 | Collections | D04, G06 | Save/reopen named filters and collections with same results; isolate workspaces and diagnose malformed saved definitions. | Open |
| C01 | E | 3 | Graph | C05, G01 | Shared graph includes linked and isolated documents; compare native ASCII/Unicode and later F02 TUI node/edge sets on empty and cyclic fixtures. | Open |
| C02 | E | 3 | Graph | C01, B04 | AND/OR/exclude filter graph with consistent edges, clear restores original graph. Compare against document filter including zero hits. | Open |
| C03 | E | 3 | Graph Presentation | C01, B03 | Deterministic multi-label colors match legend after reordering, theme switch and no-color fallback. | Open |
| C04 | H | 3 | Graph | C01 | Center local graph on current/selected document; verify cyclic, isolated and absent centers and return to global view. | Open |
| C05 | H | 2 | Links | B05 | Resolve supported Markdown/wiki links and heading targets; diagnose missing, ambiguous and escaping targets. Preserve direction and distinguish inferred edges. | Open |
| C06 | H | 2 | Links | C05 | Backlinks equal incoming explicit edges; cover self-links, cycles, ambiguous targets and removal on refresh. | Open |
| C07 | H | 3 | Navigation | C01 | Keyboard-select, open and return to prior graph state; cover empty/filtered selection, removed file and native/TUI handoff. | Open |
| C08 | H | 3 | Graph Layout | C01, B04 | Group and order nodes by labels with reproducible layout; test same seed across input order, multi-tag ties and unlabeled nodes. | Open |
| C09 | H | 3 | Relationships | B03, C05, C06 | Rank related notes locally with label/link explanations; verify tie order, no self result, no-match case and separation from explicit edges. | Implemented in `5164e54`; shared ranking and CLI `related` independently reviewed. Both macOS lanes and [all six hosted lanes](https://github.com/danielPrice01/Igneous/actions/runs/49636719192) passed at `8e14810`. |
| C10 | M | 6 | Relationships | C09, E03 | Configure link/tag/citation contributions; compare score explanations, broad vs specific labels and missing citations without dense broad-tag noise. | Open |
| C11 | M | 6 | Graph | C05, C06 | Identify orphans by documented edge semantics; test isolated, incoming-only, outgoing-only and self-linked notes. | Open |
| C12 | M | 6 | Graph | C04 | Apply configurable depth and neighborhood bounds deterministically on cyclic/high-degree graphs; validate invalid limits. | Open |
| C13 | M | 6 | Graph Presentation | C01, D11 | Show unresolved links distinct from resolved nodes; verify missing/ambiguous states and refresh after repair. | Open |
| D01 | E | 4 | Search | B05 | Fuzzy title/path results with stable ties; test Unicode, spaces, empty query, equal titles and no hits. | Implemented in `40c928d`; `rust D01`, both macOS lanes and independent review passed. |
| D02 | E | 4 | Search | B05 | Full text yields correct document and line; test repeated matches, Unicode, CRLF, large files and external updates. | Implemented in `1650748`; `rust D02`, both macOS lanes and independent review passed. |
| D03 | E | 4 | Search | B03, B05 | Find labels in indexed notes; test unknown, repeated and nested labels, and results after refresh. | CLI coverage in `c2e6a13`; `rust D03`, both macOS lanes and independent review passed. Editor pickers remain under G02. |
| D04 | H | 4 | Query | B04, B05, D01, D02, D03 | Parse documented year/status/author/tag combinations; verify quoting, missing fields, invalid syntax diagnostics and predictable results. | Implemented for CLI `list`, `search` and `grep`; `rust D04`, recursive CLI help/examples, both macOS lanes, pinned owner checks, Linux/Windows cross-target compilation and independent review passed. |
| D05 | H | 4 | Navigation | C05, D01 | Offer resolvable document completions without replacing other providers; test ambiguous paths, optional provider absence and load order. | Implemented as opt-in `:IgneousCompleteLink`; `rust D05`, `completion`, both macOS lanes, pinned owner checks, Linux/Windows cross-target compilation and independent review passed. Native Insert completion requires the Markdown parsers and is bounded to 2,000 lines and 64 KiB. |
| D06 | H | 4 | Navigation | C05, D05 | Complete headings in target document; test repeated/Unicode anchors, absent heading and stale index. | Implemented through `:IgneousCompleteLink`; `rust D06`, `completion`, both macOS lanes, pinned owner checks, Linux/Windows cross-target compilation and independent review passed. Heading IDs reflect the saved target. |
| D07 | H | 4 | Navigation | C05 | Open linked note at heading; ambiguity or missing target leaves editing intact. Check paths with spaces and no default mapping override. | Implemented as `:IgneousFollowLink`; `rust D07`, `follow`, both macOS lanes, pinned owner checks, Linux/Windows cross-target compilation and independent review passed. Saved UTF-8 notes with LF or CRLF; bounded by the backend reply size. |
| D08 | M | 6 | Collections | B07 | Track recent documents with defined recency and workspace isolation; test reopen, deletion and empty history. | Open |
| D09 | M | 6 | Collections | B07 | Explicitly add/remove/reopen bookmarks; test duplicates, missing target and workspace isolation without note edits. | Open |
| D10 | M | 6 | Search | D01, D02 | Preview selected hit with correct context; test rapid selection, removed file, empty hits and non-execution of content. | Open |
| D11 | M | 6 | Links | C05 | Surface broken file/heading targets separately from ambiguous links; rescan clears repaired diagnostics. | Open |
| D12 | M | 6 | Links | D11, B06 | Explicit rename previews affected links; cancel, ambiguity, external rename, concurrent edit, interrupted apply and recovery must preserve unrelated data. | Open |
| E01 | H | 5 | Research | B09, E02, E03 | Configurable paper template yields valid portable metadata; test missing bibliographic values, custom labels and refusal to overwrite. | Open |
| E02 | H | 5 | Research | B02 | Store reading/review status in metadata; verify round-trip, absent/custom status and preservation of unrelated fields. | Open |
| E03 | H | 5 | Research | B02 | Represent verified authors, year, source URL, DOI and citation; test partial/malformed records and no invented values. | Open |
| E04 | M | 6 | Attachments | B01, E03 | Explicitly open associated local PDF; missing, escaping or shell-like path must not launch unintended action. | Open |
| E05 | M | 6 | Research | E03, B05 | Show duplicates as candidates by DOI/normalized ID/title; test case variants, missing IDs and title false positives; never delete or merge. | Open |
| E06 | M | 6 | Research | E03 | Generate bibliography from verified metadata only; test escaping, incomplete records and deterministic output. | Open |
| E07 | M | 6 | Relationships | C09, E03 | Suggest related papers using local data; explain fixture rankings with incomplete metadata and no network. | Open |
| E08 | L | 6 | Research Exchange | E03, E06 | Import/export BibTeX; test escaping, Unicode, invalid entries, missing values and round-trip of supported fields. | Open |
| E09 | F | Future | Semantic Retrieval | B05 | If approved: prove opt-in offline semantic retrieval, ordinary search when disabled, and no required model service. | Unapproved: embeddings require separate approval |
| E10 | F | Future | Research Exchange | E03 | If approved: test optional Zotero exchange and core operation when integration/service unavailable. | Unapproved: scope and interface pending |
| F01 | E | 2–4 | CLI | B05, B04 | Test indexed document lookup/list and tag filters in P2, graph queries in P3, then search via D01–D04 in P4. Verify every §5 F01 operation via executable, JSON schema/version, exits, stderr, invalid input and byte-preserving reads. | Completed through the Phase 4 search slice; [executable contract evidence](phase-4.md#feature-evidence). |
| F02 | H | 3 | Terminal | C01 | Keyboard graph/list/preview; test resize, tiny terminal, themes, no graphics, navigation and terminal restoration after interruption. | Open |
| F03 | H | 3 | Terminal Graph | F02, C02, C03, C04, C08 | Pan/zoom, select, cluster, bound depth, filter, inspect legend/detail with keyboard; verify resize, large graph and image-free use. | Open |
| F04 | H | 3 | Editor Handoff | F02, C05 | Open explicit editor or selected Neovim instance at heading via safe argv; test spaces/metacharacters, missing editor, optional tmux and canceled selection. | Open |
| F05 | M | 6 | Media | F02, B01 | Capability-detect terminal attachment preview, retain text fallback; test direct/tmux, missing graphics, unsupported media and settings unchanged. | Open |
| F06 | M | 6 | Terminal | F02, B02 | Show Markdown preview with supported math/code/tables and fallback; test malformed input, narrow display and shared metadata semantics. | Open |
| F07 | M | 6 | Graph Export | C01 | Export stable graph JSON without editing sources; validate empty/cyclic fixtures and explicit output failure, check image output if supported. | Open |
| G01 | E | 1 | Editor Lifecycle | P0 | Lazy Markdown/command activation, config validation, health and help; repeat setup/teardown, verify no unnecessary startup job or leaked options/mappings/resources. | Implemented; [local lifecycle, health and help evidence](phase-1.md) |
| G02 | E | 4 | Picker | D01, D02, D03, C06, C09 | Documents/grep/labels/backlinks/related via optional Telescope and native fallback; compare selections, load orders and existing pickers. | Implemented as `:IgneousPick` and an optional Telescope extension; [review and load-order tests](phase-4.md#feature-evidence). |
| G03 | E | 0–6 | Compatibility | P0 | Record versions and behavioral assertions for every §6 plugin, stock and representative combinations, headless plus attached UI. See staged matrix in plan. | [Phase 1 stock and pinned owner fixtures passed locally](compatibility.md); later feature-specific checks remain open |
| G04 | H | 2–6 | Automation CLI | F01 | Exercise real agent JSON workflows from initial validation/tag/metadata/index operations through related and duplicate detection; stable errors, explicit writes only. | Open: later slices require C09 and E05 |
| G05 | H | 0–6 | Skill Steward | P0 | Reconcile portable skill and examples with actual schemas, definitions and recursive help; test isolated examples, all flags/aliases/defaults and side effects at each phase gate. | [Phase 0 update and review](phase-0.md); future phase gates and research workflow open |
| G06 | H | 4 | Configuration | B01, G01 | Apply same workspace/precedence semantics across editor, CLI and TUI; test conflicting layers, unknown keys and invalid values without mutating user config. | Implemented via `IGNEOUS_CONFIG`; `rust G06`, headless editor, TUI PTY, both macOS lanes, pinned owner checks, Linux/Windows cross-target compilation and independent review passed. Restart the editor integration to reload changed configuration. |

## Evidence and phase closure

Phase ranges begin with the first usable slice. Each listed dependency must supply a slice by then. Keep future features unscheduled and unapproved until the owner authorizes the individual feature; record `Owner approval: [decision](path)` in its evidence cell before scheduling it.

Use `Open` until the integrated skill review passes. A closed phase's skill evidence cell records `Verified by Reviewer: [review](path)` with the independent reviewer's name and a link to their actual verification record. The ledger check verifies the entry format; the integrator verifies the decision, reviewer independence and evidence.

For each accepted slice append ID, changed paths, candidate revision, baseline/red/green/full commands and results, actual platforms/versions, reviewer and limitations. Update the row's actual status with a link to that evidence. Phase 0 evidence covers the foundation only; no product feature or owner-stack compatibility result is claimed.

| Phase | Integrated candidate and suite | Skill update and independent verification | Closure |
| --- | --- | --- | --- |
| 0 | [Both macOS lanes passed; owner approved progression](phase-0.md#integrated-evidence-and-progression-decision) | Verified by Independent Phase 0 reviewer: [review](phase-0.md#independent-phase-0-skill-and-candidate-review) | Closed |
| 1 | [All six hosted jobs and the pinned owner gate passed](phase-1.md#owner-stack-follow-up) | Verified by Independent Phase 1 reviewer: [review](phase-1.md#owner-stack-follow-up) | Closed |
| 2 | Pending workspace, protocol and initial executable fixtures | Pending CLI inventory drift test and examples | Open |
| 3 | Pending graph, TUI and handoff checks; terminal/tmux capabilities unverified | Pending interactive syntax and examples | Open |
| 4 | [Integrated local checks passed; hosted verification pending](phase-4.md#integrated-checks) | Verified by Independent Phase 4 skill reviewer: [review](phase-4.md#independent-phase-4-skill-verification) | Open |
| 5 | Pending paper workflow and advanced rendering | Pending integrated research examples/schema review | Open |
| 6 | Pending approved backlog and verified distribution matrix | Pending final supported command and workflow review | Open |
