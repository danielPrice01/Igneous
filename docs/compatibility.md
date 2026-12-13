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

## Terminal runs

For F02–F05, record the terminal application/version, OS, viewport, direct vs tmux session, tmux version and graphics capability observed. Run keyboard navigation, resize to a narrow viewport and back, open a note with spaces in its path, then exit normally and interrupt. Confirm focus, cursor visibility, input echo and screen restoration. Repeat directly and in an isolated tmux server with a clean configuration. For attachment previews, test both an explicitly supported graphics terminal and absent/blocked graphics; the text fallback must remain usable. Never change the user's tmux or terminal settings. Capture visual results in an attached terminal; use headless checks for model state only.

Record the exact fixture revisions, CI tuple, steps, expected/observed behavior and untested cases in the phase ledger before claiming compatibility.
