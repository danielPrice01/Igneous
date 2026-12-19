# Igneous

Igneous is an offline Markdown knowledge manager for Neovim, with a
standalone command-line interface and terminal browser. Your notes stay
ordinary Markdown files. There is no required service or database.

## Install

Add this repository to Neovim's `runtimepath` with your plugin manager or
as a native package. Igneous supports Neovim 0.10 or newer. Display
features use Neovim's Markdown Tree-sitter parsers.

The renderer can run on its own. For the terminal browser, CLI, and
workspace features in Neovim, build the two executables with Rust 1.85 or
newer:

```sh
cargo build --locked --release -p igneous -p igneous-backend
```

Find the binaries under `target/release` (`.exe` on Windows). Put them on
`PATH` or set `cli` and `backend` to their absolute paths in
`require("igneous").setup({ ... })`.

For lazy.nvim, the following configuration builds both binaries inside the
plugin directory and points Igneous at them. Cargo must be on Neovim’s
`PATH` at install and update time. See [distribution](DISTRIBUTION.md)
for toolchain requirements and offline builds.

```lua
return {
  "danielPrice01/Igneous",
  build = "cargo build --locked --release -p igneous -p igneous-backend",
  opts = function(plugin)
    local bin = plugin.dir .. "/target/release/"
    local ext = vim.fn.has("win32") == 1 and ".exe" or ""
    return { cli = bin .. "igneous" .. ext, backend = bin .. "igneous-backend" .. ext }
  end,
}
```

## In Neovim

Open a Markdown file to see rendered headings, links, lists, and code
blocks in Normal mode. Insert and Visual modes show the original text.
Use `:IgneousToggle` to switch the current buffer between rendered and
source views. Rendering does not edit or save the file.

```lua
require("igneous").setup({
  render_math = true,
  render_tables = true,
  render_code = true,
})
```

These three display options are off by default. The plugin installs no
default mappings. See `:help igneous-setup` for configuration,
`:help igneous-folds` for opt-in heading folds, and `:checkhealth igneous`
for troubleshooting.

| Command | What it does |
| --- | --- |
| `:IgneousToggleCheckbox` | Toggle the current task in one undo step. |
| `:IgneousTOC` | Jump to a heading in this note. |
| `:IgneousPick! grep TEXT` | Preview a saved match in a read-only split. Also supports `documents`. |
| `:IgneousLibrary recent` | Browse recent notes in this workspace. Use `add`, `remove` and `bookmarks` to manage bookmarks. |
| `:IgneousLibrary save papers --tag-all paper` | Save a live filter locally. Reopen it with `:IgneousLibrary open papers`. |
| `:IgneousOpenPDF` | Open the saved note’s workspace-relative `pdf` attachment. |
| `:IgneousImage` | Preview a local PNG on the current line in supported Kitty terminals. |
| `:IgneousMermaid` | Preview a supported Mermaid flowchart as text. |
| `:IgneousBulkTags 1,3 ["paper"]` | Preview replacing tags in two loaded notes by buffer number. Confirm to edit, then save explicitly. |
| `:IgneousRefresh [DIR]` | Open or refresh the live workspace index. |
| `:IgneousPick documents [QUERY]` | Find notes by title or path. The picker also supports grep, labels, backlinks, and related notes. |
| `:IgneousGraph` | Browse the workspace graph in a split. |
| `:IgneousFollowLink` | Open the note or heading linked under the cursor. |
| `:IgneousCompleteLink` | Open link completion in Insert mode. |
| `:IgneousTags JSON_ARRAY` | Edit the current note's labels in one undo step. Save explicitly. |

Telescope is optional. If you use it, load the extension with
`require("telescope").load_extension("igneous")` and try
`:Telescope igneous documents`.

## In a terminal

With `igneous` on `PATH`, replace `notes` with your workspace directory:

```sh
igneous --workspace notes list --tag-all research
igneous --workspace notes search "methods"
igneous --workspace notes grep "experiment"
igneous --workspace notes --json validate
igneous --workspace notes --json check-links
igneous --workspace notes --json duplicates
igneous --workspace notes --json graph --orphans
igneous --workspace notes --json graph --unresolved
igneous --workspace notes bibliography
igneous --workspace notes tui
```

See the [CLI reference](docs/cli-contract.md) for graph depth and export,
weighted research suggestions, BibTeX exchange and the read-only
`rename-plan` command. It reports affected links and leaves files in place.
On macOS and Linux, `rename` can apply a restricted root-level rename after
review. Close editors first. It retains recovery copies and updates files
individually. Read the [limitations and recovery instructions](docs/cli-contract.md)
before using it.
Bibliography output requires explicit `citation_verified: true` metadata.

For darker graph labels on light backgrounds, set `IGNEOUS_THEME=light`.
In the browser, press `Tab` for the graph, `Enter` to preview a note,
`Esc` to return, and `q` to quit. Run `igneous --help` for the command
list, or `igneous COMMAND --help` for a particular command.

Set `IGNEOUS_CONFIG` to the absolute path of a YAML file to share
workspace, exclusions, and templates across the CLI, terminal browser,
and Neovim. The [knowledge-management skill](.opencode/skills/knowledge-management/SKILL.md)
has a complete CLI reference, configuration examples, and a worked
paper-note workflow.

### Check the browser on Windows

The automated interactive terminal test runs on Unix. On Windows, create two
notes with a relative link in a disposable workspace, then run
`igneous --workspace notes tui --no-color`. Check that you can select notes,
open the graph and preview, and resize the terminal. Exit with `q`, then
repeat with `Ctrl-C`; the terminal should return to a usable prompt both times.
