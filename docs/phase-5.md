# Phase 5 verification

## Offline research workflow

The paper-workflow slice (`d6bc355`) uses the existing CLI and portable
YAML frontmatter. It adds a [paper metadata reference](metadata.md#research-notes),
a [configurable template](../.opencode/skills/knowledge-management/SKILL.md#paper-note-template),
and a [worked example](../.opencode/skills/knowledge-management/SKILL.md#offline-research-workflow).
The CLI does not verify or fetch provenance, infer status, or overwrite a
note when creating a draft.

| Feature | Evidence |
| --- | --- |
| E01 | `python3 -B scripts/verify.py rust E01` tests the documented template with a custom label, omitted bibliographic fields and status, successful validation, and a no-overwrite retry. |
| E02 | `python3 -B scripts/verify.py rust E02` tests custom Unicode status, missing and legacy values, exact filtering, and preservation of bytes and unrelated fields. |
| E03 | `python3 -B scripts/verify.py rust E03` tests complete, partial, legacy and malformed records through the executable. |
| G05 | `python3 -B scripts/verify.py rust G05` verifies recursive help and runs the documented examples. The new workflow test checks the exact draft, then validates, finds and inspects the edited note, checks its related note and rejects an overwrite. |

The research acceptance tests first failed on missing or outdated examples.
The integrated focused selectors passed on macOS arm64 with Rust 1.85.0.
`python3 -B scripts/verify.py` passed on the integrated slice with Neovim
0.10.0 / Rust 1.85.0 and Neovim 0.12.4 / Rust 1.100.1. Workspace
all-targets cross-checks passed for Linux GNU and Windows MSVC x86-64.
The independent research reviewer checked the combined conventions and
tests and confirmed that both test entry points use the same status-free
starter and that each feature has a dedicated verification selector.

## Advanced Markdown rendering

The Neovim help describes the optional [display and folding controls](../doc/igneous.txt).
Math, table padding, and Igneous fenced-code colors are off by default.
Their Normal-mode display leaves the source bytes intact. Heading folding
uses a window-local expression selected by the user and Neovim's existing
fold commands.

| Feature | Focused verification |
| --- | --- |
| A03 | `python3 -B scripts/verify.py editor A03` checks inline and display math, readable unsupported expressions, fenced examples and mode transitions. |
| A04 | `python3 -B scripts/verify.py editor A04` checks alignment in an attached UI, including escaped pipes, Unicode, ragged rows and original source. |
| A05 | `python3 -B scripts/verify.py editor A05` checks installed and missing language support, unclosed fences, native highlighter coexistence and teardown in an attached UI. |
| A06 | `python3 -B scripts/verify.py editor A06` checks nested ATX and Setext headings, split-local and manual folds, and native folding behavior in an attached UI. |

The rendering review reproduced misleading previews for multiline quoted
math and stale table padding after `'ambiwidth'` changed. It also found that
a large table could create almost 30,000 padding marks. New regressions
failed before the corrections and passed afterward on Neovim 0.10.0 and
0.12.4: discontiguous quoted expressions stay as TeX, width changes refresh
padding, and a per-buffer cap of 1,024 table cell slots bounds the extra
marks without partially padding an over-budget table.
The independent recheck approved all three fixes and also verified that
changing `'emoji'` in either direction realigns tables on both Neovim versions.

## Integrated checks

- The four `editor A03`–`editor A06` selectors and the full offline
  `python3 -B scripts/verify.py` suite passed on macOS arm64 with
  Neovim 0.10.0 / Rust 1.85.0 and Neovim 0.12.4 / Rust 1.100.1.
- `python3 -B scripts/verify.py owner` passed with the pinned fixtures
  on the current macOS lane.
- `cargo check --offline --locked --workspace --all-targets` passed with
  Rust 1.85.0 for Linux GNU and Windows MSVC x86-64.

The [first hosted matrix](https://github.com/danielPrice01/Igneous/actions/runs/50207628446)
passed macOS current and Ubuntu minimum. The other four jobs timed out
in the attached table fixture before reaching its budget assertions.
The fixture now exercises one row above the same cell limit and verifies
that the later small table still aligns; a separate case checks the exact
limit. The renderer is unchanged.

The verified candidate, `1cbd99ae23199037f2bbcb8d6006f2d4870dbeaa`,
passed [all six hosted jobs](https://github.com/danielPrice01/Igneous/actions/runs/50208774278)
on `phase-5-rendering`: minimum and current toolchains on Ubuntu 24.04,
macOS 15 and Windows Server 2025. The pinned owner-plugin checks passed on
macOS current. The separate Windows interactive TUI smoke test was not run.

## Independent Phase 5 skill verification

The reviewer compared the real executable's recursive help against the
skill: all 12 commands, 27 usage lines and 13 option entries matched.
The integrated CLI tests checked the documented example arguments and
status-free, provenance-free draft before exercising note validation and
retrieval. The reviewer verified the paper metadata conventions, rendering
defaults and fallbacks, native highlighting coexistence, and window-local
folding against the implementation and help. The independent recheck
confirmed the corrected link to the `meeting` template and approved the
skill.
