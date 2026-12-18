# Offline verification

From the repository root run `python scripts/verify.py` (or `python3 scripts/verify.py`).
No package installation or network access is part of verification. Put Python 3.9+
(the ledger uses `graphlib`),
Neovim, `rustc`, Cargo, rustfmt, Clippy and a working platform linker on `PATH` first. Provision
the [pinned Lua tools and Neovim definitions](lua-tooling.md) for the full suite.
With rustup, select an **already installed** toolchain. The default suite
needs no third-party Neovim plugin. Child processes have a two-minute timeout.
Provision the locked Rust dependencies beforehand with `cargo fetch --locked`
using the same Cargo home as the verifier.

| Selector | What runs |
| --- | --- |
| `all` (default) | All selectors. Each selector is attempted even if an earlier one fails. |
| `infra` | Verify invocation outside the repository, invalid arguments and failure handling for missing programs (injected independently of the host search path). |
| `contracts` | Checks on the documented wire transcript, cancellation/error envelopes, proposed CLI grammar and machine-output example. No product executable is required. |
| `nvim` | Version check and headless scratch-buffer test using the bundled Markdown Tree-sitter parser, inline virtual text, extmark inspection and namespace cleanup. Checks that source text survives. |
| `rust [FEATURE_ID]` | Check the toolchain and run Cargo fmt, check, Clippy and tests for the shared Rust workspace. Select `B01`–`B07` for workspace behavior, `B08` for nested labels, `B09` for explicit CLI template creation, `C01`, `C04` or `C08` for the shared graph, `C05` or `C06` for links, `C09` for related notes, `D01`–`D04` for fuzzy, full-text, label and metadata search through core and CLI, `D05`–`D07` for document and heading completion and cursor link resolution through core and protocol, `F01` or `G04` for CLI contracts and skill coverage, or `G06` for shared configuration. Cargo dependency resolution is offline and locked. |
| `backend [B07]` | Build the pinned private backend and exercise lazy, asynchronous Neovim refresh, live index updates, shared workspace configuration (G06), failure and teardown. Use `backend B07` to isolate workspace switching, old graph roots and worker shutdown. The Rust suite separately tests the wire protocol. |
| `parity` | Compare the shared core, public CLI and private backend against one fixture before and after an atomic save. Covers a Unicode path, malformed metadata, Unix symlink containment, and graph filters with exact parent, descendant and overlapping labels (B08). |
| `tags` | Build the `igneous` executable and exercise Neovim tag editing, undo, byte preservation, malformed input and stale-write rejection. |
| `graph` | Build the private backend and check native Unicode and ASCII graph views, labels and colors, local graph selection, safe opening and return, isolated notes, read-only buffers and teardown. |
| `follow` | Build the private backend and exercise `:IgneousFollowLink` in Neovim with exact paths, Unicode headings, CRLF/BOM, ambiguous and escaping links, stale buffers and existing keymaps. |
| `completion` | Build the private backend and exercise native Insert-mode completion for local Markdown and wiki links, including escaped paths and heading IDs, stale replies and coexistence with existing completion. |
| `picker` | Exercise all five native pickers, result selection, exact labels, literal paths, and rejection of selection after teardown. `rust G02` checks the shared provider protocol. |
| `tui` | Check CLI usage and handoff to an isolated Neovim server. On Unix, exercise the real browser in a PTY: list, graph, preview, resize, shared configuration precedence, escaping note content, local editor handoff and terminal restoration. Compare exact node and edge sets with both Neovim graph modes on shared empty and cyclic fixtures. |
| `ledger [FEATURE_ID]` | Run the ledger test suite, then validate the planning ledger, optionally for one feature (e.g. `python scripts/verify.py ledger A01`). |
| `editor [FEATURE_ID]` | Run the isolated Phase 1 headless editor tests; choose `G01`, `A01`, `A02`, or `G03` to run one feature. |
| `lua` | Run StyLua, Luacheck and LuaLS against the editor code and test fixtures, using the pinned Neovim 0.10.0 definitions in both lanes. |
| `owner [PROFILE]` | Run the pinned owner-plugin compatibility fixtures. Set `IGNEOUS_OWNER_REPOS` to an absolute directory containing the Git repositories named by `tests/phase1/owner-pins.json`. Profiles are `navigation`, `editing`, `presentation`, `combined`, and `picker`. The picker profile checks native/Telescope selection in both load orders. Telescope needs ripgrep on `PATH` for the navigation profile. This selector is separate from `all`. |

The B09 CLI tests cover case variants and filesystem directory aliases where
the test volume supports them, concurrent creates, and symlink rejection. On
Unix they also force a short write with a process file-size limit and verify
that creation reports an I/O failure while leaving the partial note untouched.

Run `python scripts/verify.py rust G05` for the skill's recursive CLI inventory
and executable examples, including the offline paper-note workflow from
template creation through validation, search and related-note retrieval.
Use `rust E01`, `rust E02`, and `rust E03` to check the documented template,
reading status, and paper provenance separately.

Run `python scripts/verify.py editor A03` through `editor A06` for math
previews, pipe-table alignment, fenced-code highlighting, and heading folds.
The table, code, and fold fixtures verify behavior in an attached Neovim UI.

**Windows console smoke test:** In a disposable workspace, create two Markdown
notes with a relative link. Run `igneous tui --no-color` from Windows Terminal
or the console. Check list selection with Up/Down and j/k, Tab for the graph,
Enter to preview, and Esc to return. Resize to a few rows and restore the
window. Check that q returns to a usable prompt, then relaunch and repeat
with Ctrl-C. The automated Windows selector checks the CLI usage paths.

Run `python scripts/verify.py rust B10` for metadata ordering in the core,
CLI, skill help and examples, and Unix TUI. To exercise sorting in the Windows
console, give the two notes distinct numeric `priority` fields and launch
`igneous tui --sort-by priority --descending`. Check that the higher
priority appears first and that Tab switches views without losing selection.

Exit codes: **0** passed, **1** a check failed (including a missing tool), **2**
command syntax error. Neovim runs with no init, plugins, swap or ShaDa and
temporary XDG homes. The Rust executable and Neovim scratch data live outside
the source tree. `VERIFY_NVIM` and `VERIFY_RUST` optionally assert exact
version numbers (e.g. `0.10.0`); otherwise the floor and capability tests apply.

The owner selector exports only the pinned commits into a temporary runtime,
sets temporary Neovim state and home directories, and does not load a live
Neovim config. Hosted CI provisions and runs it on the current macOS lane.

When adding or renaming a Vim help topic, regenerate `doc/tags` from the
repository root with `nvim --headless -u NONE -i NONE -n -c 'helptags doc' -c 'qa'`.
The G01 suite checks the shipped topics without generating tags at runtime.

## Version decisions

| Tool | Minimum probe lane | Current probe lane | Basis |
| --- | --- | --- | --- |
| Neovim | 0.10.0 | 0.12.4 | `virt_text_pos = "inline"` appeared in 0.10.0. Both probes require a functioning bundled `markdown` parser. |
| Rust and Cargo | 1.85.0 | 1.100.1 | The owner approved moving the Phase 0 baseline from 1.61 to 1.85 for the patched capability filesystem crates and the event-based YAML parser used by the shared core. The Neovim minimum is unchanged. |

`.github/workflows/verify.yml` defines six jobs: the two paired lanes on each of
`ubuntu-24.04`, `macos-15` and `windows-2025`. CI provisions exact tool releases
and Python 3.13.9 before the offline checks; actions are referenced by commit.
Hosted OS images receive provider updates. Bumping a lane requires matching the
workflow and this table and rerunning the probes.

## Coverage boundary

The tool probes establish API availability; the `editor` tests cover the Phase 1
product's behavior. See [Phase 1 evidence](phase-1.md) and [compatibility](compatibility.md)
for screen appearance, plugin load-order evidence and the scope of owner-stack
testing. The stock headless suite alone does not establish these results.

The Rust workspace pins `cap-std` and `cap-fs-ext` 4.0.3 for directory-handle
operations, `yaml-rust2` 0.13.2 for bounded event-based decoding,
`pulldown-cmark` 0.13.6 for links and headings, and `serde_json` 1.0.157 for
the CLI and backend wire format. Template creation uses
`unicode-normalization` 0.1.25 to reject canonically equivalent exclusion
aliases before opening a new file. The
macOS traversal uses the already-locked `rustix` and `libc` versions for
opening search-only directory handles. The executable probe continues to
verify portable success and usage exit codes.

## Local evidence (2026-12-12–13)

On macOS 26.6.2 arm64 with Python 3.14.7:

* Red: `python3 tests/test_verify.py` ran three tests with five failed assertions
  before `scripts/verify.py` existed; each invocation reported the absent runner.
* Green: `python3 scripts/verify.py infra` ran three tests successfully.
* `python3 scripts/verify.py` passed with both exact toolchain pairs above
  (three infrastructure tests, three contract tests, both API probes and six
  ledger tests covering 70 feature IDs). Provisioning ran separately.
* `python3 scripts/verify.py ledger G05` passed separately. The independent
  reviewer also ran `python3 -B scripts/verify.py infra` and
  `python3 -B scripts/verify.py ledger` successfully.
* `actionlint .github/workflows/verify.yml` (1.7.7) passed static validation.

Linux and Windows results require actual runs; defining a CI job is not a pass.
