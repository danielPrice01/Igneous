# Igneous

Browse, connect and edit a folder of Markdown notes in Neovim. Find a paper by
author, follow a link to a specific heading, or see which notes point back to
the one you’re reading. The same workspace opens in a standalone terminal
browser and a scriptable CLI.

Your Markdown files are the source of truth. Igneous works offline, needs no
account or database, and installs no default keymaps.

[Install](#install) · [Try the demo](#try-the-demo) · [Rendering](#rendering) ·
[Search and navigation](#search-and-navigation) · [Graph](#graph) ·
[Research notes](#research-notes) · [Terminal](#terminal) · [Troubleshooting](#troubleshooting)

![Normal mode in Neovim with shaded headings and aligned observation counts](docs/images/normal.png)

*The demo notebook in Neovim with Habamax and table alignment enabled.
The images here use the text and highlight attributes captured from Neovim’s UI grid.*

## Install

| What you want | What you need |
| --- | --- |
| Markdown display, heading navigation, folds and checkboxes | Neovim 0.10+ with the `markdown` parser. Add `markdown_inline` for inline styling. |
| Live indexing, workspace pickers, graphs and link navigation | The plugin and `igneous-backend` |
| Tag editing, library commands and the full editor workflow | Install both `igneous` and `igneous-backend` alongside the plugin |
| Standalone searches and terminal browser | Just the `igneous` executable |

### lazy.nvim

Save this plugin spec in your lazy.nvim configuration. It builds both tools
on install and update. Neovim needs access to Cargo from Rust 1.85+ and a
native linker. See [platform prerequisites and offline builds](DISTRIBUTION.md).

```lua
return {
  "danielPrice01/Igneous",
  main = "igneous",
  build = "cargo build --locked --release -p igneous -p igneous-backend",
  opts = function(plugin)
    local bin = plugin.dir .. "/target/release/"
    local ext = vim.fn.has("win32") == 1 and ".exe" or ""
    return {
      cli = bin .. "igneous" .. ext,
      backend = bin .. "igneous-backend" .. ext,
      render_tables = true,
      render_math = true,
      render_code = true,
    }
  end,
}
```

For **editor display only**, omit `build` and replace the entire `opts`
function with `opts = { render_tables = true, render_math = true }`.
For an existing installation, run `:Lazy update Igneous` and restart Neovim.
Run `:checkhealth igneous` to check the parsers and renderer.

### Other plugin managers and standalone builds

Put this repository on Neovim’s `runtimepath` as a plugin or native package.
The runtime plugin registers the commands automatically. To build the tools,
run this from the repository root.

```sh
cargo build --locked --release -p igneous -p igneous-backend
```

Put both executables from `target/release` on `PATH` (include the `.exe`
suffix on Windows), or set absolute paths in the plugin options as above.
The lazy.nvim spec sets paths inside Neovim only. For shell commands, add
the binary directory to your shell’s `PATH` or invoke the executable by path.

## Try the demo

The [manual testing branch](https://github.com/danielPrice01/Igneous/tree/manual-testing/manual-testing)
has a fictional field notebook with ten linked notes. Clone it separately so
your installed plugin stays on the current version.

```sh
git clone --depth 1 --branch manual-testing https://github.com/danielPrice01/Igneous.git igneous-demo
cd igneous-demo/manual-testing/notes
nvim Methods/Counting.md
```

1. Scroll to **Paired observations**. Press `i`, then `Esc`. Look at the
   heading labels, bold text, table columns and the formula below them.
2. Run `:IgneousTOC` and choose the second **Notes** heading. The line
   numbers distinguish the two entries.
3. Run `:IgneousRefresh .` to index the ten notes. Move onto the `Bridge` link
   near the top of the file and run `:IgneousFollowLink`.
4. Run `:IgneousPick backlinks` to find references to the bridge. Compare
   with `:IgneousPick related` to see the evidence for each suggestion.
5. Run `:IgneousGraph unicode {"all":["paper"]}` to see the three papers.
   Move to a note and run `:IgneousGraphOpen`. Use `:close` to return.

## Rendering

**Normal mode** opens a reading view by default. Igneous uses the Markdown
syntax trees to hide formatting marks while leaving the file untouched.
Terminal Neovim uses a fixed text size, so headings have a level label and
your theme’s `CursorLine` background.

| Markdown source | Reading view |
| --- | --- |
| `## Results` | **H2 Results** |
| `***test***`, `**bold**`, `_italic_` | ***test***, **bold**, *italic* |
| `~~old~~`, `<u>review</u>` | ~~old~~ and underlined review |
| `[Counts](counts.md)`, `[[Bridge]]` | Counts and Bridge as link labels |
| `$\alpha + x^2 \leq \infty$` | α + x² ≤ ∞ with `render_math = true` |

Igneous temporarily enables conceal in the Markdown window, including the
cursor line. This can also reveal the effects of other plugins’ conceal rules.
Set `reading_view = false` to keep Igneous highlights without hiding syntax
or changing window options. Press `i` or `v` to inspect a link destination.

**Insert and Visual modes** remove Igneous decorations. Neovim and other
plugins can keep their syntax colors. Compare the same table with the image
at the top of the page.

![Insert mode shows the original pipe spacing and no heading backgrounds](docs/images/insert.png)

Use `:IgneousToggle` to switch display on or off for one buffer. The following
options default to `false`. Add them to your existing setup table, since a
second `setup()` call resets omitted options to their defaults.

| Option | Effect in Normal mode |
| --- | --- |
| `render_tables` | Align pipe tables using display spaces and the delimiter row. |
| `render_math` | Show supported TeX in place, including Greek letters, operators, simple scripts, bars and single-character fractions. Unsupported expressions stay as TeX. |
| `render_code` | Highlight fenced languages with installed parsers and queries. An active native Tree-sitter highlighter keeps control. |

For heading folds, use these settings in a Markdown window or your Markdown
ftplugin. Use `za` to toggle a fold, `zo` to open it and `zc` to close it.

```lua
vim.opt_local.foldexpr = "v:lua.require'igneous'.foldexpr()"
vim.opt_local.foldmethod = "expr"
```

## Search and navigation

Start Neovim in your notes directory or use `:cd /path/to/notes` followed by
`:IgneousRefresh`. Passing a folder to `:IgneousRefresh DIR` targets that
index request. Pickers and graphs still use your workspace configuration
and working directory.
A plain folder works without initialization. The backend starts on demand,
indexes saved Markdown files recursively and watches for external changes.
Run refresh again after an external edit if the results look stale.

| Task | Neovim command |
| --- | --- |
| Fuzzy search by title or path | `:IgneousPick documents bridge` |
| Find literal, case-sensitive text | `:IgneousPick grep tram` |
| Preview a saved result in a read-only split | `:IgneousPick! grep tram` or `:IgneousPick! documents` |
| Browse tags and matching notes | `:IgneousPick labels` |
| See incoming links or suggested reading | `:IgneousPick backlinks` or `:IgneousPick related` |
| Follow a local Markdown or wiki link, including a heading | `:IgneousFollowLink` |
| Jump within the current note | `:IgneousTOC` |
| Browse recent files or bookmarks | `:IgneousLibrary recent` or `:IgneousLibrary bookmarks` |
| Bookmark or unbookmark the current note | `:IgneousLibrary add` or `:IgneousLibrary remove` |
| Save and reopen a live filter | `:IgneousLibrary save papers --tag-all paper` then `:IgneousLibrary open papers` |

**Link completion** works in Insert mode after `[[` or `[text](`. Add `#`
to complete a saved heading. To opt into a shortcut, put this line in your
Markdown ftplugin and press F8 while typing a link.

```lua
vim.keymap.set("i", "<F8>", "<Cmd>IgneousCompleteLink<CR>", { buffer = true })
```

**Telescope** is optional. Load the extension after Telescope setup with
`require("telescope").load_extension("igneous")` and try
`:Telescope igneous documents`. The native pickers use `vim.ui.select`.

## Graph

`:IgneousGraph` opens a read-only split. Each arrow points to a linked note.
`:IgneousLocalGraph` centers on the current note and its incoming and outgoing
neighbors. From a graph row, use the same command to change the center.

<img src="docs/images/graph.png" width="420" alt="Three papers with four directed links and a legend for methods and noise/tram">

The demo filter selects notes tagged `paper`. Each note’s first tag in byte
order determines its color and legend entry, so the three papers can have
different colors. Set `graph_colors = false` to keep only the text labels.

```vim
:IgneousGraph unicode {"all":["paper"],"any":["methods","noise/tram"],"exclude":["archived"]}
:IgneousGraph ascii
```

The first command requires every `all` tag, at least one `any` tag and no
excluded tags. The second clears the filters and uses ASCII arrows. Set
`graph_open_on_enter = true` to opt into Enter on new graph buffers when
the key is free.

## Research notes

A note can be plain Markdown. Add YAML frontmatter when you want to filter
by metadata. This example comes from the fictional demo workspace.

```markdown
---
title: "Short noise bursts and missed calls"
authors: ["Ada Finch", "Eli Reed"]
year: 2024
status: read
tags: [paper, soundscape, noise/tram, methods]
---

# Short noise bursts and missed calls

Compare [[Bridge#First tram]] with [the counts](../Methods/Counting.md).
```

- Use `:IgneousTags ["paper","methods"]` to **replace** the saved note’s
  tags. For several loaded notes, check buffer numbers with `:ls`, then
  preview `:IgneousBulkTags 1,3 ["paper"]` before confirming.
- Run `:IgneousToggleCheckbox` on a task line. Checkbox and tag edits are
  undoable in the buffer. Use `:write` to save each changed note.
- Run `:IgneousOpenPDF` for a trusted workspace-relative `pdf` attachment,
  `:IgneousImage` on a local PNG link in a supported Kitty terminal, or
  `:IgneousMermaid` inside a supported flowchart fence for a text preview.

### Shared configuration and templates

Set `IGNEOUS_CONFIG` to the absolute path of a YAML file before launching
Neovim or the CLI. Replace the workspace path below with your own.

```yaml
workspace: /absolute/path/to/notes
exclude:
  - drafts
templates:
  paper: |
    ---
    tags: [paper]
    status: unread
    ---
    # Reading notes

    ## Evidence

    ## Open questions
```

Run `igneous new paper reading.md` to create a note from the template.
The command refuses to overwrite an existing file. An explicit workspace
wins over configuration, then Igneous looks for a vault and falls back to
the working directory. See [workspace rules](docs/workspace.md) and the
[portable skill and paper workflow](SKILL.md#offline-research-workflow).

## Terminal

From the demo’s `notes` directory, run `igneous --workspace . tui`. Use
`IGNEOUS_THEME=light` for a light terminal or add `--no-color` to the command.

| Keys | Action |
| --- | --- |
| `j` / `k`, `Enter`, `Esc` | Select a note, preview it and return |
| `Tab`, `h` / `l` | Switch between list and graph, browse outgoing links |
| `g`, `?` | Group by label and show the legend in the graph |
| `d`, `f`, `x` | Narrow to neighbors, filter by primary tag, clear interactive filters |
| `m`, `+` / `-` | Open the directed link matrix and zoom |
| `q` or `Ctrl-C` | Exit |

### CLI examples

```sh
igneous --workspace . tags
igneous --workspace . list --tag-all paper --year 2024 --sort-by status
igneous --workspace . search bridge
igneous --workspace . grep tram
igneous --workspace . related Papers/Masking.md
igneous --workspace . --json graph --center Papers/Masking.md --depth 2
igneous --workspace . --json graph --orphans
igneous --workspace . --json graph --unresolved
igneous --workspace . --json validate
igneous --workspace . --json check-links
igneous --workspace . --json duplicates
```

Use `igneous --help` or `igneous COMMAND --help` for syntax. The
[CLI contract](docs/cli-contract.md) covers JSON output, exit codes,
weighted suggestions, BibTeX exchange, graph export and editor handoff.
Bibliography output requires explicit `citation_verified: true` metadata.

For a rename, start with the read-only `rename-plan` command. On macOS and
Linux, `rename` supports restricted root-level moves with recovery copies.
Close editors first and read the [recovery instructions](docs/cli-contract.md)
because updates apply one file at a time.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| Normal and Insert look alike | Try `## Results` and toggle twice with `:IgneousToggle`. Check that `reading_view` is enabled. Plain paragraphs may look identical. |
| No decorations | Run `:setlocal filetype? buftype?` in the note. Defaults require `markdown` and an empty buffer type. Check `:checkhealth igneous` for parser errors. Buffers over 2,000 lines or 64 KiB stay in source view. |
| A table stays uneven | Enable `render_tables`, check the delimiter row and remove tabs. Tables over 32 columns or 240 display cells are skipped. |
| Search returns the wrong notes | Check `:pwd` and `IGNEOUS_CONFIG`, save the file, then run `:IgneousRefresh` from your notes directory. |
| Workspace commands fail | Check the configured binary paths. If using `PATH`, run `:echo executable('igneous-backend')` and `:echo executable('igneous')`. Each should return 1. |

## Reference

- [Neovim help](doc/igneous.txt) or `:help igneous-setup` and `:help igneous-commands`
- [Metadata](docs/metadata.md), [link resolution](docs/links.md) and [backend protocol](docs/backend-protocol.md)
- [SKILL.md](SKILL.md) for the complete CLI inventory and examples for external agents
- [Building and validating binaries](DISTRIBUTION.md)

The interactive terminal test runs on Unix. On Windows, try the demo with
`igneous --workspace . tui --no-color`, open the graph and preview, resize
the terminal and exit. Repeat with Ctrl-C and check that the prompt works
after both exits.
