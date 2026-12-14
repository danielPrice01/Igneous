local api = vim.api
local path = debug.getinfo(1, "S").source:sub(2)
vim.opt.runtimepath:prepend(vim.fn.fnamemodify(path, ":p:h:h:h"))

local ns = api.nvim_create_namespace("igneous.render")
local other_ns = api.nvim_create_namespace("phase1.foreign")
local win = api.nvim_get_current_win()
local buf = api.nvim_create_buf(false, true)
api.nvim_win_set_buf(win, buf)
api.nvim_set_option_value("filetype", "markdown", { buf = buf })
api.nvim_set_option_value("conceallevel", 0, { win = win })
api.nvim_set_option_value("concealcursor", "v", { win = win })
vim.cmd.colorscheme("habamax")

local lines = {
  "Plain text with [brackets] and unclosed *emphasis.",
  "",
  "# ATX **bold**",
  "",
  "Setext title",
  "------------",
  "",
  "- unordered",
  "  * nested",
  "",
  "+ another unordered",
  "",
  "12. ordered",
  "",
  "3) ordered",
  "",
  "> Quote",
  "> > nested quote",
  "",
  "- - -",
  "",
  "π *café **nested*** _em_ __strong__ ~~gone~~ `*literal*`",
  "",
  "See [link](https://example.test), <https://example.test>, <a@example.test>",
  "",
  "[reference][KEY] [key][] [Key] [broken][absent]",
  "",
  "[key]: /a",
  "",
  "```markdown",
  "# stays code **literal**",
  "```",
  "",
  "    indented *code*",
  "",
  "~~~example",
  "unterminated, # *literal*",
}
api.nvim_buf_set_lines(buf, 0, -1, false, lines)
local foreign = api.nvim_buf_set_extmark(buf, other_ns, 2, 0, {
  virt_text = { { "foreign", "Comment" } },
  virt_text_pos = "eol",
})
api.nvim_win_set_cursor(win, { 4, 0 })
api.nvim_buf_set_mark(buf, "a", 5, 0, {})
vim.fn.setreg("q", "kept")
local original_tick = api.nvim_buf_get_changedtick(buf)
local original_undo = vim.fn.undotree()
local original_modified = vim.bo[buf].modified

local render = require("igneous.render")
render.paint(buf)

local function decorations(buffer)
  return api.nvim_buf_get_extmarks(buffer, ns, 0, -1, { details = true })
end

local marks = decorations(buf)
local function highlight(line, col, group)
  local row = line - 1
  for _, mark in ipairs(marks) do
    local start_row, start_col, details = mark[2], mark[3], mark[4]
    if
      details.hl_group == group
      and (start_row < row or (start_row == row and start_col <= col))
      and (row < details.end_row or (row == details.end_row and col < details.end_col))
    then
      return details
    end
  end
end

local function expect_highlight(line, col, group)
  return assert(highlight(line, col, group), ("line %d byte %d needs %s"):format(line, col, group))
end

local function expect_marker(line, col, group)
  local details = expect_highlight(line, col, group)
  assert(details.end_row == line - 1 and details.end_col == col + 1, "only the marker cell should be highlighted")
end

for _, mark in ipairs(marks) do
  assert(mark[2] ~= 0, "plain and incomplete syntax should retain its presentation")
  assert(mark[4].conceal == nil, "renderer must coexist with existing window conceal settings")
  assert(mark[4].virt_text == nil, "renderer must not cover source cells or foreign decorations")
end

expect_highlight(3, 2, "@markup.heading.1")
expect_highlight(3, 8, "@markup.strong")
expect_highlight(5, 0, "@markup.heading.2")
expect_highlight(6, 0, "@markup.heading.2")
expect_marker(8, 0, "@markup.list")
expect_marker(9, 2, "@markup.list")
expect_marker(11, 0, "@markup.list")
expect_highlight(13, 2, "@markup.list")
expect_highlight(15, 1, "@markup.list")
expect_highlight(17, 2, "@markup.quote")
expect_marker(17, 0, "@punctuation.special")
expect_marker(18, 2, "@punctuation.special")
expect_highlight(20, 2, "@punctuation.special")

local inline = lines[22]
local function byte(text, needle)
  return assert(text:find(needle, 1, true)) - 1
end
expect_highlight(22, byte(inline, "café"), "@markup.italic")
expect_highlight(22, byte(inline, "nested"), "@markup.italic")
expect_highlight(22, byte(inline, "nested"), "@markup.strong")
expect_highlight(22, byte(inline, "_em_") + 1, "@markup.italic")
expect_highlight(22, byte(inline, "__strong__") + 2, "@markup.strong")
expect_highlight(22, byte(inline, "gone"), "@markup.strikethrough")
assert(not highlight(22, byte(inline, "literal"), "@markup.italic"))

expect_highlight(24, byte(lines[24], "[link]") + 1, "@markup.link.label")
expect_highlight(24, byte(lines[24], "(https:") + 1, "@markup.link.url")
expect_highlight(24, byte(lines[24], "<https:") + 1, "@markup.link.url")
expect_highlight(24, byte(lines[24], "a@example"), "@markup.link.url")
for _, label in ipairs({ "[reference]", "[key]", "[Key]" }) do
  expect_highlight(26, byte(lines[26], label) + 1, "@markup.link.label")
end
assert(not highlight(26, byte(lines[26], "broken"), "@markup.link.label"))

expect_highlight(30, 0, "@markup.raw")
expect_highlight(31, 0, "@markup.raw.block")
expect_highlight(32, 0, "@markup.raw")
expect_highlight(34, 4, "@markup.raw.block")
expect_highlight(36, 0, "@markup.raw")
expect_highlight(37, 0, "@markup.raw.block")
assert(not highlight(31, 0, "@markup.heading.1"))
assert(not highlight(31, 15, "@markup.strong"))
assert(not highlight(34, 14, "@markup.italic"))
assert(not highlight(37, 17, "@markup.italic"))

render.paint(buf)
assert(#decorations(buf) == #marks, "repaint should replace existing decorations")

local blank = api.nvim_create_buf(false, true)
render.paint(blank)
assert(#decorations(blank) == 0)
assert(#decorations(buf) == #marks, "painting another buffer must not interfere")
api.nvim_buf_set_lines(blank, 0, -1, false, { "## One", "", "## Two" })
api.nvim_set_option_value("modifiable", false, { buf = blank })
render.paint(blank)
assert(#decorations(blank) == 2)
assert(not vim.bo[blank].modifiable)
api.nvim_set_option_value("modifiable", true, { buf = blank })
api.nvim_buf_set_lines(blank, 0, -1, false, { "plain" })
render.paint(blank)
assert(#decorations(blank) == 0, "repaint must remove marks for vanished syntax")
api.nvim_buf_delete(blank, { force = true })
render.clear(blank)
render.paint(blank)

local get_parser = vim.treesitter.get_parser
local get_string_parser = vim.treesitter.get_string_parser
local large = api.nvim_create_buf(false, true)
api.nvim_buf_set_lines(large, 0, -1, false, { "# Small" })
render.paint(large)
assert(#decorations(large) == 1)
local parser_calls = 0
rawset(vim.treesitter, "get_string_parser", function(...)
  parser_calls = parser_calls + 1
  return get_string_parser(...)
end)
local wide_line = "# " .. ("x"):rep(65536)
api.nvim_buf_set_lines(large, 0, -1, false, { wide_line })
render.paint(large)
assert(parser_calls == 0, "oversized buffers should not request a synchronous parse")
assert(#decorations(large) == 0 and api.nvim_buf_get_lines(large, 0, 1, false)[1] == wide_line)
api.nvim_buf_set_lines(large, 0, -1, false, vim.split(("\n"):rep(2000), "\n"))
render.paint(large)
assert(parser_calls == 0, "very long buffers should stay in source view")
api.nvim_buf_set_lines(large, 0, -1, false, { "# Small again" })
render.paint(large)
assert(parser_calls == 1 and #decorations(large) == 1, "render after the buffer shrinks")
api.nvim_buf_delete(large, { force = true })

rawset(vim.treesitter, "get_string_parser", function()
  error("fixture: missing Tree-sitter parser")
end)
render.paint(buf)
rawset(vim.treesitter, "get_string_parser", get_string_parser)
assert(#decorations(buf) == 0, "a missing parser should fall back to source")

local language_add = vim.treesitter.language.add
local block_only = api.nvim_create_buf(false, true)
api.nvim_buf_set_lines(block_only, 0, -1, false, { "# Heading", "", "**bold**" })
rawset(vim.treesitter.language, "add", function(lang, ...)
  if lang == "markdown_inline" then
    error("fixture: unavailable inline parser")
  end
  return language_add(lang, ...)
end)
render.paint(block_only)
rawset(vim.treesitter.language, "add", language_add)
assert(#decorations(block_only) == 1, "unloadable inline parser should retain block decorations")
api.nvim_buf_set_lines(block_only, 2, 3, false, { "**bold again**" })
render.paint(block_only)
assert(#decorations(block_only) == 2, "inline decorations recover when parser is available")
api.nvim_buf_delete(block_only, { force = true })

local alternate = api.nvim_create_buf(false, true)
api.nvim_set_option_value("filetype", "markdown", { buf = alternate })
api.nvim_buf_set_lines(alternate, 0, -1, false, { "# Heading", "local value = 1" })
render.paint(alternate)
assert(#decorations(alternate) == 1, "fixture starts with Markdown decorations")
vim.treesitter.language.register("lua", "markdown")
vim.treesitter.start(alternate)
local native_parser = assert(get_parser(alternate))
assert(native_parser:lang() == "lua", "fixture must use the bundled alternate parser")
native_parser:parse(true)
assert(#vim.treesitter.get_captures_at_pos(alternate, 1, 0) > 0, "fixture must use the native highlighter")
render.paint(alternate)
assert(get_parser(alternate) == native_parser, "painting must preserve the highlighter's cached parser")
assert(#vim.treesitter.get_captures_at_pos(alternate, 1, 0) > 0, "painting must preserve native highlights")
assert(#decorations(alternate) == 0, "a non-Markdown mapping should fall back to source")
api.nvim_buf_delete(alternate, { force = true })
vim.treesitter.language.register("markdown", "markdown")

for _, filetype in ipairs({ "markdown", "pandoc" }) do
  local explicit = api.nvim_create_buf(false, true)
  vim.bo[explicit].filetype = filetype
  api.nvim_buf_set_lines(explicit, 0, -1, false, { "# Heading", "local value = 1" })
  vim.treesitter.start(explicit, "lua")
  local active = assert(get_parser(explicit, "lua"))
  render.paint(explicit)
  assert(get_parser(explicit, "lua") == active, "rendering must not take over an explicitly requested native parser")
  api.nvim_buf_delete(explicit, { force = true })
end

local custom = api.nvim_create_buf(false, true)
api.nvim_set_option_value("filetype", "pandoc", { buf = custom })
api.nvim_buf_set_lines(custom, 0, -1, false, { "# Heading with **emphasis**" })
render.paint(custom)
assert(#decorations(custom) == 2, "configured alternate filetypes should still render as Markdown")
api.nvim_buf_delete(custom, { force = true })

render.paint(buf)
render.clear(buf)
render.clear(buf)
assert(#decorations(buf) == 0)
assert(#api.nvim_buf_get_extmark_by_id(buf, other_ns, foreign, {}) ~= 0)
assert(vim.deep_equal(api.nvim_buf_get_lines(buf, 0, -1, false), lines))
assert(api.nvim_buf_get_changedtick(buf) == original_tick)
assert(vim.deep_equal(vim.fn.undotree(), original_undo))
assert(vim.bo[buf].modified == original_modified)
assert(vim.deep_equal(api.nvim_win_get_cursor(win), { 4, 0 }))
assert(vim.deep_equal(api.nvim_buf_get_mark(buf, "a"), { 5, 0 }))
assert(vim.fn.getreg("q") == "kept")
assert(vim.wo[win].conceallevel == 0)
assert(vim.wo[win].concealcursor == "v")
