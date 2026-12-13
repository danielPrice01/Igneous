# Owner stack and terminal compatibility (G03)

## Phase 0 evidence

The project checkout supplied no owner lockfile, configuration, parser revisions or terminal profile. The macOS agent shell reported Neovim v0.12.4, `TERM=xterm-256color`, no attached stdout TTY, no `TERM_PROGRAM` or `TMUX`, and no `tmux` executable on PATH. These observations identify the probe environment only. They do not establish the owner's versions, terminal graphics capabilities or project support floor.

A stock `nvim --clean --headless -n -i NONE` session selected the built-in `habamax` colorscheme, set the buffer filetype to Markdown, created an extmark, split the window and removed the mark successfully. No project plugin or third-party plugin was loaded. Visual coexistence, owner-stack behavior and terminal cleanup have not been verified.

## Editor fixtures and acceptance checks

Use the CI-maintained minimum/current Neovim matrix on Linux, macOS and Windows. First run with stock Neovim and no optional plugins. When owner input is available, record the plugin repositories and exact revisions, dependencies, parser revisions, load triggers and relevant settings in an isolated fixture. Resolve the identities of `FloatingWindow` and `home` with the owner. Provision pinned fixtures before offline checks; never load or modify the owner's live configuration. Record unavailable fixtures as untested.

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
| RPC-attached UI | The screen grid shows a rendered list marker and readable item text in both splits in Normal mode, including on return from Insert and all three Visual modes. Those modes and teardown show the baseline source. Foreign virtual text stays visible, a Markdown scratch float displays its source, and the grid cell corresponding to a native search target still displays that target. |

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

The synthetic configuration models shared editor state via public Neovim APIs.
The suite does not load an owner plugin or the owner's configuration. The plugin
rows above still need pinned fixtures and actual observations, including the
`FloatingWindow` and `home` identities. Attached grid checks cover displayed text
and columns; they do not establish terminal appearance or plugin-specific UI
coexistence.

## Terminal runs

For F02–F05, record the terminal application/version, OS, viewport, direct vs tmux session, tmux version and graphics capability observed. Run keyboard navigation, resize to a narrow viewport and back, open a note with spaces in its path, then exit normally and interrupt. Confirm focus, cursor visibility, input echo and screen restoration. Repeat directly and in an isolated tmux server with a clean configuration. For attachment previews, test both an explicitly supported graphics terminal and absent/blocked graphics; the text fallback must remain usable. Never change the user's tmux or terminal settings. Capture visual results in an attached terminal; use headless checks for model state only.

Record the exact fixture revisions, CI tuple, steps, expected/observed behavior and untested cases in the phase ledger before claiming compatibility.
