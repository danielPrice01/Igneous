# Phase 4 verification

The initial integrated code candidate was `9a17303016741bce0d28620d5afdf1e9716f8ce1`
on `phase-4`. The public interfaces are documented in the [CLI contract](cli-contract.md),
[workspace contract](workspace.md), [Neovim help](../doc/igneous.txt), and
[knowledge-management skill](../.opencode/skills/knowledge-management/SKILL.md).

## Feature evidence

| Features | Integrated evidence |
| --- | --- |
| D01–D04, F01 | `rust D01` through `rust D04` exercise fuzzy title/path ranking, literal grep, exact labels and metadata predicates. `rust F01` passed all 25 CLI tests on Rust 1.85.0, including machine output, errors and recursive help/examples. A closed-stdout pipe probe returned exit 1 on macOS. |
| D05–D07 | `completion`, `follow`, and the corresponding Rust selectors exercise document and heading completion, Unicode, escaped destinations, old or changed targets, backend bounds, and existing mappings and completion providers. |
| B07–B08, G06 | `backend B07`, `rust B07`, `rust B08`, `rust G06`, `backend`, `parity`, and `tui` exercise root selection, literal exclusions, watcher isolation, exact nested labels and configured CLI/editor/TUI precedence. |
| G02 | `rust G02`, `picker`, and `owner picker` exercise shared documents, literal grep, labels, backlinks and related notes, native navigation, both pinned Telescope load orders and safe alternate selection. Independent review found the original unbounded picker grep and alternate-open bypass; focused regressions passed after correction. |
| B09 | `rust B09` passed all six template cases, including simultaneous creation, symlinks, Unicode alias rejection, and injected write failure. The decomposed-filename test reproduced the exclusion bypass before the fix. `new` writes through an exclusively created handle; a failed write can leave an incomplete file, and a retry never overwrites it. |
| B10 | `rust B10` covers metadata types, missing values, stable path ties, exact keys, CLI flags and document/graph order in a Unix PTY. `rust G02` and `owner picker` verify the same order for Neovim and confirm typing a short Telescope prompt filters rows without reordering metadata matches. |

## Integrated checks

- The offline `python3 -B scripts/verify.py` suite passed on macOS arm64 with
  Neovim 0.10.0 / Rust 1.85.0 and Neovim 0.12.4 / Rust 1.100.1.
- `python3 -B scripts/verify.py owner` passed on the current macOS lane with
  the pinned owner fixtures, including the two Telescope load orders.
- `cargo check --offline --locked --workspace --all-targets` passed locally
  for the Linux GNU and Windows MSVC x86-64 targets on Rust 1.85.0.
- The independent Phase 4 code reviewer confirmed fixes for the picker
  selection and search bounds, sorting parity, and the template
  non-clobber and exclusion edge cases.
- The Unix PTY suite exercises the real TUI. The separate Windows
  interactive console smoke test remains unrun.

The [first hosted run](https://github.com/danielPrice01/Igneous/actions/runs/50102995629)
passed both Linux and both macOS lanes. Both Windows lanes failed the
Neovim live-index, picker and link-following checks while using the runner's
short-form temp path. The follow-up compares canonical paths in these
checks and keeps file identity checks before moving the cursor.
Independent review of the Windows fix confirmed that canonical comparison
retains workspace containment and the existing file and content checks.
The [second hosted run](https://github.com/danielPrice01/Igneous/actions/runs/50104729174)
cleared the original failures and exposed another raw-path assertion in
the configured workspace fixture. The configured workspace, workspace
switching and optional Telescope fixtures now compare canonical paths
while still checking the exact expected root or note.

The verified candidate, `7f14a4ff97ae3bad213521ee755b601822a5ba3d`, passed
[all six hosted jobs](https://github.com/danielPrice01/Igneous/actions/runs/50107427380):
minimum and current toolchains on Ubuntu 24.04, macOS 15 and Windows Server
2025, including the pinned owner-plugin check on macOS current. The
Phase 4 continuation branch is `phase-4-search`.

## Independent Phase 4 skill verification

The independent Phase 4 skill reviewer compared the integrated executable's
top-level and recursive help with `SKILL.md`: 12 commands, 27 usage lines
and 13 option entries matched, including `new` and the sort flags. Five
help/version examples passed in the independent inspection. The integrated
CLI test passed all 18 exact argument-vector examples on both macOS lanes,
compared LF and CRLF inventories, and checked the exact new-note bytes.
The reviewer also checked the workspace and picker workflows against the
implementation and rechecked the corrected Neovim command table and
Unicode exclusion wording. Interactive TUI prose examples were reviewed
against help and source; the integrated PTY suite covered terminal behavior.
