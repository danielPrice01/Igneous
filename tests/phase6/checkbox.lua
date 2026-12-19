local api = vim.api
local root = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p:h:h:h")
vim.opt.runtimepath:prepend(root)

local igneous = require("igneous")
igneous.setup({ backend = false, cli = false })
local buf = api.nvim_get_current_buf()
vim.bo.filetype = "markdown"
vim.bo.fileformat = "dos"
vim.bo.endofline = false
local lines = {
  "---",
  "examples:",
  "  - [ ] metadata",
  "---",
  "",
  "[ ] prose",
  "",
  "- [ ] Přehled [x]  ",
  "  continuation [x]",
  "  1. [X] nested",
  "> + [x] quoted",
  "",
  "- [x]without a space",
  "- \\[x] escaped",
  "- `[x]` inline code",
  "- prose [ ]",
  "",
  "```markdown",
  "- [x] fenced",
  "```",
  "",
  "    - [ ] indented code",
  "",
  "<pre>",
  "- [ ] HTML block",
  "</pre>",
}
api.nvim_buf_set_lines(buf, 0, -1, false, lines)
vim.bo.modified = false
vim.fn.setreg("a", "keep register a")
vim.fn.setreg('"', { "keep unnamed" }, "V")
local register = vim.fn.getreginfo('"')
local keymaps = api.nvim_get_keymap("n")
rawset(vim, "notify", function() end)

-- Separate, typed user commands exercise Neovim's normal undo blocks.
local function command(keys)
  api.nvim_feedkeys(api.nvim_replace_termcodes(keys, true, false, true), "xt", false)
end

local function toggle(row, col)
  api.nvim_win_set_cursor(0, { row, col or 0 })
  command(":IgneousToggleCheckbox<CR>")
end

assert(vim.fn.exists(":IgneousToggleCheckbox") == 2, "checkbox command is registered")
api.nvim_win_set_cursor(0, { 6, 0 })
command("A changed<Esc>")
lines[6] = "[ ] prose changed"
toggle(8, 10)
lines[8] = "- [x] Přehled [x]  "
assert(vim.deep_equal(api.nvim_buf_get_lines(buf, 0, -1, false), lines), "only the marker byte changes")
assert(vim.deep_equal(api.nvim_win_get_cursor(0), { 8, 10 }))
command("u")
lines[8] = "- [ ] Přehled [x]  "
assert(vim.deep_equal(api.nvim_buf_get_lines(buf, 0, -1, false), lines), "one undo keeps the prior user edit")
command("<C-r>")
lines[8] = "- [x] Přehled [x]  "
assert(vim.deep_equal(api.nvim_buf_get_lines(buf, 0, -1, false), lines), "one redo reapplies the toggle")
toggle(8)
toggle(10)
toggle(11)
lines[8], lines[10], lines[11] = "- [ ] Přehled [x]  ", "  1. [ ] nested", "> + [ ] quoted"
assert(vim.deep_equal(api.nvim_buf_get_lines(buf, 0, -1, false), lines))
assert(vim.bo.modified and vim.bo.fileformat == "dos" and not vim.bo.endofline)
assert(vim.deep_equal(vim.fn.getreginfo('"'), register) and vim.fn.getreg("a") == "keep register a")
assert(vim.deep_equal(api.nvim_get_keymap("n"), keymaps))

local function unchanged(row)
  local tick, undo = api.nvim_buf_get_changedtick(buf), vim.fn.undotree().seq_cur
  toggle(row)
  assert(api.nvim_buf_get_changedtick(buf) == tick, "must not edit row " .. row)
  assert(vim.fn.undotree().seq_cur == undo, "must not create an undo entry")
end

for _, row in ipairs({ 3, 6, 9, 13, 14, 15, 16, 19, 22, 25 }) do
  unchanged(row)
end
vim.bo.readonly = true
unchanged(8)
vim.bo.readonly = false
vim.bo.modifiable = false
unchanged(8)
vim.bo.modifiable = true
vim.bo.undolevels = -1
unchanged(8)
vim.bo.undolevels = -123456 -- Inherit global 'undolevels'.
vim.bo.filetype = "text"
unchanged(8)
vim.bo.filetype = "markdown"
vim.bo.buftype = "nofile"
unchanged(8)
vim.bo.buftype = ""
igneous.setup({ enabled = false })
unchanged(8)
igneous.setup({ backend = false, cli = false })

local get_parser = vim.treesitter.get_string_parser
rawset(vim.treesitter, "get_string_parser", function()
  error("fixture: Markdown parser unavailable")
end)
unchanged(8)
local parses = 0
rawset(vim.treesitter, "get_string_parser", function()
  parses = parses + 1
  error("fixture: oversized buffer should not reach Markdown parser")
end)
api.nvim_buf_set_lines(buf, -1, -1, false, { ("x"):rep(65536) })
unchanged(8)
assert(parses == 0, "skip oversized buffers before parsing")
rawset(vim.treesitter, "get_string_parser", get_parser)

api.nvim_buf_set_lines(buf, 0, -1, false, { "---", "items:", "  - [ ] YAML value" })
unchanged(3)
api.nvim_buf_set_lines(buf, 0, -1, false, { "prior", "- [\t] task" })
api.nvim_buf_set_text(buf, 0, 0, 0, 5, { "edited" })
api.nvim_win_set_cursor(0, { 2, 0 })
vim.cmd.IgneousToggleCheckbox()
assert(api.nvim_get_current_line() == "- [x] task")
vim.cmd.undo()
assert(vim.deep_equal(api.nvim_buf_get_lines(buf, 0, -1, false), { "edited", "- [\t] task" }))
vim.cmd.IgneousToggleCheckbox()
api.nvim_buf_set_text(buf, 0, 0, 0, 6, { "later" })
vim.cmd.undo()
assert(vim.deep_equal(api.nvim_buf_get_lines(buf, 0, -1, false), { "edited", "- [x] task" }))
vim.cmd.undo()
assert(vim.deep_equal(api.nvim_buf_get_lines(buf, 0, -1, false), { "edited", "- [\t] task" }))

igneous.teardown()
assert(vim.fn.exists(":IgneousToggleCheckbox") == 0)
print("A07 checkbox checks passed")
