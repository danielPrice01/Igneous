# Owner stack and terminal compatibility (G03)

## Phase 0 evidence

The project checkout supplied no owner lockfile, configuration, parser revisions or terminal profile. The macOS agent shell reported Neovim v0.12.4, `TERM=xterm-256color`, no attached stdout TTY, no `TERM_PROGRAM` or `TMUX`, and no `tmux` executable on PATH. These observations identify the probe environment only. They do not establish the owner's versions, terminal graphics capabilities or project support floor.

A stock `nvim --clean --headless -n -i NONE` session selected the built-in `habamax` colorscheme, set the buffer filetype to Markdown, created an extmark, split the window and removed the mark successfully. No project plugin or third-party plugin was loaded. Visual coexistence, owner-stack behavior and terminal cleanup have not been verified.

## Editor fixtures and acceptance checks

Use the CI-maintained minimum/current Neovim matrix on Linux, macOS and Windows. First run with stock Neovim and no optional plugins. Record exact plugin and parser revisions, dependencies, load triggers and relevant settings in isolated fixtures. Provision pinned fixtures before offline checks; never load or modify the owner's live configuration. Record unavailable or incompatible fixtures as untested or unsupported, respectively.

For each row run a baseline with the project disabled and repeat with it enabled. Run each plugin individually with its required dependencies, in both supported load orders. Repeat in three combined profiles: navigation (pickers, marks and file managers), editing (motions, editing tools, parser/context and LSP), and presentation (window, start screen, statusline, bufferline, icons and theme). Finally exercise a representative combined owner configuration.

| Fixture | Comparison with baseline |
|---|---|
| telescope.nvim | Find and grep select the same fixture files; existing picker mappings still work. |
| neo-tree.nvim | Create, rename and delete a fixture note from the tree; check the index when B06 lands. |
| oil.nvim | Directory buffers remain unrendered; rename/delete still work and B06 observes them. |
| flash.nvim | Jump to the same source position across rendered and source views. |
| harpoon v2 | Mark, leave and return to the same document. |
| nvim-treesitter | Compare highlights, folds and text objects in a Markdown note with fenced code. |
| nvim-treesitter-context | Scroll nested headings in splits; context follows the correct window. |
| nvim-lspconfig | Attach a local test server; compare diagnostic and completion results before and after teardown. |
| lualine.nvim | Statusline settings and visible components survive buffer and mode changes. |
| bufferline.nvim | Navigate tabs and open/close project scratch buffers without stray entries. |
| Comment.nvim | Compare a comment toggle and undo on the same lines. |
| mini.surround | Compare a surround edit, text-object selection and undo. |
| nvim-web-devicons | Check icon presentation when present and legible text when absent. |
| FloatingWindow | Open/close its scratch window; verify focus, contents and options. |
| home | Launch without a file, then open a note and return; verify the start screen. |
| Habamax | Select `habamax`, switch themes, then switch back; verify linked groups and readable text. |

Phase 1 exercises startup, teardown and rendering with two windows showing one buffer. Switch among Normal, Insert and all Visual modes; check source bytes, undo history, registers, mappings, foreign extmarks and local conceal options against the baseline. Check jumps and displayed columns with an attached UI. Repeat feature-dependent rows when their index, picker or scratch-view APIs land. A successful startup alone does not pass a row.

## Phase 1 basic regression fixtures

[`tests/phase1/compatibility.lua`](../tests/phase1/compatibility.lua) runs each
configuration in a fresh Neovim process with a temporary Markdown file and stock
`habamax`. It compares stock and synthetic configurations with Igneous disabled
and enabled, including setup before and after the synthetic fixture.

| Configuration | Acceptance checks |
|---|---|
| Stock | The same Markdown buffer is shown in two splits. Normal, Insert and all three Visual modes preserve source, changedtick, undo history, registers and the user mark. Mark jump, native search, macro, undo and redo keep their behavior. The fixture on disk stays unchanged. |
| Synthetic coexistence | The same checks run with a buffer-local jump mapping, a statusline, a closed manual fold, a foreign virtual-text extmark and a conceal extmark. Both load orders preserve that state and leave the two distinct window-local conceal settings intact after teardown. |
| RPC-attached UI | Both splits style the original list marker in Normal mode, including on return from Insert and all three Visual modes. Those modes and teardown show baseline source attributes. Foreign virtual text and conceal on the same cells remain visible, a scratch float displays its source, and the grid cell corresponding to a native search target still displays that target. |

Run directly from the repository root with the Neovim version under test:

```sh
nvim --headless -u NONE -i NONE -n --noplugin -l tests/phase1/compatibility.lua
nvim --headless -u NONE -i NONE -n --noplugin -l tests/phase1/compatibility.lua ui
```

The `ui` invocation attaches a 100×24 RPC UI to each child Neovim; it requires
neither a terminal UI nor a graphical display. Append `baseline` to either
invocation to run only the two project-disabled control sessions. On the Phase 0
base (`297bb5e`), the control sessions pass; without `baseline`, the expected
failure is `module 'igneous' not found` when the first enabled session attempts
setup.

Both commands passed on macOS arm64 with Neovim 0.10.0 and 0.12.4 in a temporary
assembly of the Phase 1 lifecycle, renderer and presentation modules.

## Phase 1 pinned owner fixtures

The [pin manifest](../tests/phase1/owner-pins.json) matches the local owner
lockfile. The custom plugins are `danielPrice01/FloatingWindow` and
`danielPrice01/home`. `python3 scripts/verify.py owner` is a separate offline gate after
provisioning; see [verification](verification.md) for the environment and
profiles. The fixtures do not load the owner's live init or use the compiled
parsers from their cache. Stock Markdown parsers shipped with each tested
Neovim release are used, including tests alongside pinned Tree-sitter plugins.

| Profile | Measured behavior |
| --- | --- |
| Navigation | Telescope file and grep pickers; Neo-tree and Oil open, rename and delete disposable files; Flash source-column jump; Harpoon file selection and saved cursor. |
| Editing | Tree-sitter highlighting and folds; context geometry and focus in a real attached grid; LSP attachment, diagnostics, completion and detach with the pinned Marksman configuration and a fake in-process transport; Comment and surround edits with undo. |
| Presentation | Lualine and bufferline screen content, buffer switching and devicons; FloatingWindow scratch behavior and resize; Home startup screen and session picker; Habamax theme links. |
| Representative combined | File-manager navigation, Harpoon return to notes, comment and undo, statusline, bufferline and icons together, with both setup orders. |

On macOS arm64 the complete suite passed on Neovim 0.12.4. At the product
minimum (0.10.0), the owner Telescope pin rejects versions below 0.11
(its README specifies 0.11.7), the nvim-treesitter `main` pin requires 0.12,
and the nvim-lspconfig pin requires 0.11.3. These are restrictions of those
specific owner pins, not changes to Igneous's minimum. The owner fixture
does not claim coverage of separately installed Tree-sitter text objects,
a real Marksman process, or terminal/tmux behavior. File-manager changes are
tested here as editor operations; index updates require B06.

## Terminal runs

For F02–F05, record the terminal application/version, OS, viewport, direct vs tmux session, tmux version and graphics capability observed. Run keyboard navigation, resize to a narrow viewport and back, open a note with spaces in its path, then exit normally and interrupt. Confirm focus, cursor visibility, input echo and screen restoration. Repeat directly and in an isolated tmux server with a clean configuration. For attachment previews, test both an explicitly supported graphics terminal and absent/blocked graphics; the text fallback must remain usable. Never change the user's tmux or terminal settings. Capture visual results in an attached terminal; use headless checks for model state only.

Record the exact fixture revisions, CI tuple, steps, expected/observed behavior and untested cases in the phase ledger before claiming compatibility.
