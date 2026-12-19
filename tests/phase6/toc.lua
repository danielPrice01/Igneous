local api = vim.api
local root = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p:h:h:h")
vim.opt.runtimepath:prepend(root)

local igneous = require("igneous")
igneous.setup({ backend = false, cli = false })
local buf, win = api.nvim_get_current_buf(), api.nvim_get_current_win()
vim.bo.filetype = "markdown"
local lines = {
  "# Repeat ###",
  "",
  "  ### 嵌套 child",
  "",
  "Repeat",
  "======",
  "",
  "continued",
  "title",
  "-----",
  "",
  "```markdown",
  "# Fenced",
  "```",
  "",
  "> # Quoted",
  "",
  "- # In a list",
  "",
  "######",
}
api.nvim_buf_set_lines(buf, 0, -1, false, lines)
vim.bo.modified = false
vim.cmd("7,11fold")
local tick, undo = api.nvim_buf_get_changedtick(buf), vim.fn.undotree()
local maps = api.nvim_get_keymap("n")

local items, options, choose
local picker_calls, notices = 0, 0
local native_select = vim.ui.select
local function fake_select(rows, opts, done)
  picker_calls = picker_calls + 1
  items, options, choose = rows, opts, done
end
vim.ui.select = fake_select
rawset(vim, "notify", function()
  notices = notices + 1
end)
local function cursor(row, col)
  assert(vim.deep_equal(api.nvim_win_get_cursor(win), { row, col or 0 }), "unexpected source cursor position")
end

assert(vim.fn.exists(":IgneousTOC") == 2, "TOC command is registered")
vim.cmd.IgneousTOC()
assert(#items == 5, "only document headings are shown")
assert(options.prompt:match("Igneous") and options.prompt:match("headings"))
assert(options.format_item(items[1]) == "H1 Repeat (line 1)")
assert(options.format_item(items[2]) == "    H3 嵌套 child (line 3)", "section level keeps skipped levels")
assert(options.format_item(items[3]) == "H1 Repeat (line 5)", "repeated headings have different line labels")
assert(options.format_item(items[4]) == "  H2 continued title (line 8)", "Setext uses the full title")
assert(options.format_item(items[5]) == "          H6 (untitled) (line 20)")
choose(items[3], 3)
cursor(5)
choose(items[1], 1)
cursor(5)
vim.cmd.IgneousTOC()
choose(items[2], 2)
cursor(3, 0) -- The start of the source heading line, including indentation.
vim.cmd.IgneousTOC()
choose(nil, nil)
cursor(3)
assert(api.nvim_buf_get_changedtick(buf) == tick and not vim.bo.modified)
assert(vim.deep_equal(api.nvim_buf_get_lines(buf, 0, -1, false), lines))
assert(vim.deep_equal(vim.fn.undotree(), undo) and vim.deep_equal(api.nvim_get_keymap("n"), maps))
assert(vim.wo.foldmethod == "manual" and vim.fn.foldclosed(8) == 7, "the manual fold remains closed")

-- Exercise the stock keyboard selector with a deterministic inputlist response.
vim.ui.select = native_select
local native_inputlist = vim.fn.inputlist
rawset(vim.fn, "inputlist", function(choices)
  assert(choices[4]:find("H1 Repeat (line 5)", 1, true))
  return 3
end)
vim.cmd.IgneousTOC()
cursor(5)
rawset(vim.fn, "inputlist", native_inputlist)
vim.ui.select = fake_select

vim.cmd.IgneousTOC()
local prior_items, prior_choose = items, choose
vim.cmd.IgneousTOC()
prior_choose(prior_items[1], 1)
cursor(5)
choose({ line = 1 }, 1)
cursor(5)

vim.cmd.IgneousTOC()
api.nvim_buf_set_lines(buf, -1, -1, false, { "a new line" })
choose(items[1], 1)
cursor(5)
vim.cmd.IgneousTOC()
vim.bo.filetype = "text"
choose(items[1], 1)
cursor(5)
vim.bo.filetype = "markdown"

vim.cmd.IgneousTOC()
vim.cmd.vsplit()
local split = api.nvim_get_current_win()
assert(split ~= win and api.nvim_win_get_buf(split) == buf)
choose(items[1], 1)
cursor(5)
vim.cmd.close()

local other = api.nvim_create_buf(true, false)
vim.cmd.IgneousTOC()
api.nvim_win_set_buf(win, other)
choose(items[1], 1)
assert(api.nvim_get_current_buf() == other and api.nvim_win_get_cursor(win)[1] == 1)
api.nvim_win_set_buf(win, buf)
vim.cmd.vsplit()
vim.cmd.IgneousTOC()
vim.cmd.close()
choose(items[1], 1)
cursor(5)

vim.cmd.IgneousTOC()
igneous.setup({ backend = false, cli = false })
choose(items[1], 1)
cursor(5)
vim.cmd.IgneousTOC()
igneous.teardown()
choose(items[1], 1)
cursor(5)
assert(vim.fn.exists(":IgneousTOC") == 0)
igneous.setup({ backend = false, cli = false })

local function unavailable()
  local calls, messages = picker_calls, notices
  vim.cmd.IgneousTOC()
  assert(picker_calls == calls and notices == messages + 1, "skip the picker and report why")
end
api.nvim_win_set_buf(win, other)
unavailable() -- Non-Markdown.
vim.bo.filetype = "markdown"
unavailable() -- Empty Markdown.
api.nvim_buf_set_lines(other, 0, -1, false, { "---", "# YAML comment", "title: Incomplete metadata" })
unavailable() -- Unterminated frontmatter is not a source of document headings.
api.nvim_buf_set_lines(other, 0, -1, false, { "# Heading" })
local get_parser = vim.treesitter.get_string_parser
rawset(vim.treesitter, "get_string_parser", function()
  error("fixture: Markdown parser unavailable")
end)
unavailable()
rawset(vim.treesitter, "get_string_parser", get_parser)
api.nvim_buf_set_lines(other, -1, -1, false, { ("x"):rep(65536) })
unavailable()
print("A09 table of contents checks passed")
