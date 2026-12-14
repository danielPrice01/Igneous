# Phase 1 evidence and interfaces

Phase 1 starts from `297bb5e`. The [feature ledger](features.md) remains the
status index. Phase 0 supplies Neovim and Rust probes; there was no product
plugin or rendering suite at that baseline.

| Slice | Accountable agent | Boundary and acceptance cases |
| --- | --- | --- |
| G01 | Editor Lifecycle | The plugin entry point only registers triggers. Eligible Markdown buffers or explicit project commands activate Lua; other filetypes and special buffers preserve native behavior. Validate configuration before applying it; failed reconfiguration preserves effective state. Repeat setup and teardown, verify owned-resource cleanup and help/health availability. Simulate a missing parser without preventing edits. |
| A01 | Renderer | Render headings, emphasis, strike, lists, blockquotes, rules, links and fenced code using native Tree-sitter and an owned extmark namespace. Exercise nested/malformed/incomplete Markdown, Unicode, empty buffers, repeated painting and parser absence; create no text changes or unrelated decorations. |
| A02 | Editor Lifecycle | Present only in Normal mode by default and show source in every other mode. Toggle independently per buffer. Check the same buffer in multiple windows, distinct buffers, mode transitions, editing and undo/redo, preservation of registers, marks and unrelated extmarks, and cleanup on teardown. |
| G03 (basic) | Compatibility | Check stock Neovim, theme switching, coexistence with preexisting editor state and attached-UI appearance. Owner stack checks use isolated fixtures when the inputs in [compatibility](compatibility.md) are provided. |

The lifecycle hands eligible buffer IDs to `igneous.presentation` through
`attach`, `detach`, `toggle` and `teardown`. Presentation owns mode and
visibility tracking. It delegates buffer-owned decoration to
`igneous.render.paint(buf)` and `igneous.render.clear(buf)`. Neither production
module supplies a separate Markdown parser or starts a Rust process.

## Verification entries

Run `python3 scripts/verify.py editor FEATURE_ID` for `G01`, `A01`, `A02` or
`G03`. Each case runs in a separate headless Neovim process without user
configuration, using `tests/phase1/`. The complete `editor` selector runs all
four in dependency order. G03 also attaches an RPC UI to verify actual screen
cells separately from headless editor state. Record minimum and current
version results for both sets of checks.

The verifier's red check was `python3 scripts/verify.py infra`: the selector
was absent from help and A01 dispatch fell through to the Rust probe. After
adding explicit editor dispatch, all four infrastructure checks passed.

On Neovim 0.12.4, a whole-buffer paint of 10,000 repeated Markdown lines took
about 474 ms; 50,000 took about 2.86 s. The first `editor A01` run with a size
regression fixture failed because oversized buffers still requested a parse.
The renderer now falls back to source above 2,000 lines or 64 KiB and resumes
rendering after the buffer shrinks.

## Feature evidence

| Slice | Red result | Green checks and scope |
| --- | --- | --- |
| G01 | Lifecycle test against the baseline failed because `:IgneousToggle` was absent. | `python3 scripts/verify.py editor G01` passed on Neovim 0.10.0 and 0.12.4, including an independent run. Exercises actual runtime loading, configuration, disable and teardown, command ownership, help and health. |
| A01 | Isolated test failed on the missing renderer. The size regression later failed on an unbounded parse. | `python3 scripts/verify.py editor A01` passed on both versions. Covers block and inline structures, nested syntax, multibyte columns, repetition, missing parsers, large-note fallback and source integrity. The author also exercised a Habamax TUI for marker cells, search/spell and fenced-language highlighting. An independent run passed the selector. |
| A02 | Isolated test failed on the missing presentation module. Independent review reproduced an inactive-split API edit retaining a stale marker, and a live `ambiwidth` change that kept the previous marker width. | `python3 scripts/verify.py editor A02` passed on both versions, as did the attached-UI inactive-split regression in `editor G03`. Changing `ambiwidth` invalidates the existing paint, and redraw detects stale extmarks in an unfocused split. An independent run passed the mode suite before the follow-up fixes. |
| G03 (basic) | Stock and synthetic baseline controls passed at `297bb5e`; enabling the project failed on the missing module. | `python3 scripts/verify.py editor G03` passed on both versions with stock Neovim and synthetic coexistence controls, headless and attached RPC UI. Owner lockfile/configuration and unresolved plugin identities still block owner-specific results. |

Reference-link rendering recognizes labels with Neovim's case conversion,
which does not cover Unicode case folds such as `ß` and `ss`. Link resolution
and related diagnostics are outside Phase 1. A missing or unloadable inline
parser leaves the block decorations and source text usable.
Installing a previously missing parser may require restarting Neovim.

The independent rendering reviewer re-ran `editor A01`, `editor A02`, and
`editor G03` after the fixes on both macOS Neovim versions. Boundary probes
rendered at exactly the size limits, then fell back one line or byte above
them. The reviewer found no release blocker.

Independent G01 probes caught a lifecycle augroup collision, a teardown that
could stop when a hook was already gone, a health report that accepted an
invalid parser library, and missing help tags on a bare `runtimepath`. The
lifecycle now removes only its own hooks, health checks parser loading, and
the help gives explicit `:helptags` instructions. The reviewer re-ran the
selector and each probe on both macOS Neovim versions and signed off.

## Independent skill exercise

The reviewer inspected the integrated checkout and found no public CLI.
In a temporary workspace, they used the manual workflow to reuse a label,
search for duplicate candidates, create a note without overwriting,
validate YAML and source metadata, and resolve relative links. They checked
the existing note and source excerpt byte-for-byte. In clean Neovim 0.10.0
and 0.12.4 sessions, they exercised the documented `:helptags`, help, health,
toggle in two splits, optional setup and teardown without changing saved
notes. Both editor suites passed independently. The skill now gives the
included help topics and describes parser loading and large-buffer fallback
explicitly.

## Integrated verification

The staged tree was exported to a clean directory with spaces in its path
and an isolated home. `python3 -B scripts/verify.py` passed both macOS
toolchain lanes from that export, including all Lua gates and both kinds of
G03 fixtures. The export contained the same files and bytes after the run.

An additional macOS smoke test put Igneous in an isolated native `pack/*/start`
directory and opened a Markdown file as a startup argument. Both versions
registered `:IgneousToggle`, rendered the list marker and left the saved file
unchanged. A fresh run of the CI Lua provisioning script also passed
checksum validation and the full macOS current-lane verifier.

The [first hosted Phase 1 run](https://github.com/danielPrice01/Igneous/actions/runs/49141696279)
passed five of six jobs. Windows with the minimum toolchain failed inside
the verifier; the public job annotation only exposed the exit code. The
verifier now annotates the failing selector and child diagnostic in CI
without changing the local exit status. The new infrastructure test
initially failed on the absent annotation.

The [diagnostic run](https://github.com/danielPrice01/Igneous/actions/runs/49142054320)
identified a Neovim 0.10.0 Windows `:helptags` error (`E151`) with the
spaced installation path. Igneous now ships `doc/tags` with the help file.
The G01 test first failed (`E149`) on the missing shipped index, then
passed on both local macOS versions by opening every help topic directly.

The [shipped-help run](https://github.com/danielPrice01/Igneous/actions/runs/49142323818)
passed the Windows minimum help checks and caught a second fixture issue:
runtime globbing selected the installed parser instead of the invalid test
library. The fixture now passes that library's explicit path to Neovim's
real loader, so it tests the health diagnostic independently of discovery
order.

All six jobs passed in the
[final hosted run](https://github.com/danielPrice01/Igneous/actions/runs/49142641940)
for `48bfe15`, including stock and synthetic compatibility. The first
independent skill review passed for that revision.

## Owner-stack follow-up

The owner flagged the compatibility gap, and the local lockfile identified
the exact installed plugins, including `FloatingWindow` and `home`. The
follow-up compares those pinned revisions in isolated Neovim processes.
It also checks foreign decorations on the same cells,
parser identity when a different Tree-sitter language is active, diagnostics
for render failures, and byte preservation through native reload.

- The attached grid reproduced same-cell overlap: Igneous's list and quote
  glyphs hid a foreign overlay and conceal character. The markers now use
  highlighting in place; both setup orders preserve the foreign cells.
- The parser ownership test reproduced replacement of a native parser when
  another integration explicitly started it on the buffer. Rendering now
  parses a bounded snapshot without replacing Neovim's active parser.
- The lifecycle fault test injected an invalid inline query after painting
  block marks. It previously reported no rendering problem; health now
  reports the error, partial marks are removed, and the next successful
  paint recovers without touching other decorations.
- The native reload fixture swaps a CRLF file with no final newline by
  same-directory rename. `:checktime` removes the old highlights and
  paints the new heading; both mode changes and teardown preserve exact
  file bytes.
- The [pinned owner profiles](compatibility.md#phase-1-pinned-owner-fixtures)
  ran with the published Git objects and temporary home and XDG directories.
  The current macOS hosted lane provisions these same objects before the
  offline owner checks.

The independent follow-up review confirmed the skill still matches the public
help and empty CLI inventory. The reviewer reran A01 and the G03 attached-UI
fixture on both versions and confirmed parser ownership and preservation of
same-cell foreign decorations. The complete verifier passed locally on both
macOS toolchain lanes.

[Hosted verification](https://github.com/danielPrice01/Igneous/actions/runs/49343446823)
passed all six jobs on `960fd93`, including the pinned owner gate on macOS
current. Phase 1 is closed. G03 remains in progress for features that depend
on later phases; the tested scope is recorded in [compatibility](compatibility.md).
