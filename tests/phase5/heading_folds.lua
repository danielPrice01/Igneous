local api = vim.api
local file = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p")
if not vim.env.IGNEOUS_ATTACHED_FIXTURE then
  dofile(vim.fs.joinpath(vim.fs.dirname(file), "attached.lua"))(file)
  print("A06 heading fold checks passed (attached UI)")
  return
end
vim.opt.runtimepath:prepend(vim.fn.fnamemodify(file, ":p:h:h:h"))

local igneous = require("igneous")
local buf = api.nvim_get_current_buf()
vim.bo[buf].filetype = "markdown"
local lines = {
  "Preamble",
  "",
  "# Parent",
  "Parent body",
  "",
  "## Child",
  "Child body",
  "",
  "#### Deep (skipped level)",
  "Deep body",
  "",
  "Another child",
  "-------------",
  "",
  "```markdown",
  "# Literal heading",
  "```",
  "",
  "> # Quoted heading",
  "> Quote body",
  "",
  "# Sibling",
  "Sibling body",
}
api.nvim_buf_set_lines(buf, 0, -1, false, lines)
vim.bo[buf].modified = false
local tick, undo = api.nvim_buf_get_changedtick(buf), vim.fn.undotree()

local folding = api.nvim_get_current_win()
vim.wo.foldexpr = "0"
vim.wo.foldmethod = "manual"
vim.cmd.vsplit()
local foreign = api.nvim_get_current_win()
vim.wo.foldexpr = "1"
vim.wo.foldtext = "'user fold'"
vim.cmd("15,17fold")
local function manual_fold_unchanged()
  api.nvim_win_call(foreign, function()
    assert(vim.wo.foldmethod == "manual" and vim.wo.foldexpr == "1" and vim.wo.foldtext == "'user fold'")
    assert(vim.fn.foldclosed(16) == 15 and vim.fn.foldclosedend(16) == 17)
  end)
end

igneous.setup()
manual_fold_unchanged()
api.nvim_set_current_win(folding)
assert(vim.wo.foldmethod == "manual" and vim.wo.foldexpr == "0", "Igneous never installs folding")
vim.wo.foldlevel = 99
vim.wo.foldenable = true
vim.wo.foldexpr = "v:lua.require'igneous'.foldexpr()"
vim.wo.foldmethod = "expr"
assert(vim.fn.foldlevel(1) == 0 and vim.fn.foldlevel(3) == 1)
assert(vim.fn.foldlevel(6) == 2 and vim.fn.foldlevel(9) == 3, "nested headings compress skipped levels")
assert(vim.fn.foldlevel(12) == 2 and vim.fn.foldlevel(13) == 2, "Setext heading starts at the title")
assert(vim.fn.foldlevel(16) == 2 and vim.fn.foldlevel(19) == 2, "code and quote examples do not start sections")
assert(vim.fn.foldlevel(22) == 1, "next top-level sibling resets the hierarchy")

api.nvim_win_set_cursor(folding, { 9, 0 })
vim.cmd.normal({ "zc", bang = true })
assert(vim.fn.foldclosed(10) == 9 and vim.fn.foldclosedend(10) == 11, "native zc closes the selected heading")
vim.cmd.redraw()
assert(vim.fn.screenpos(folding, 10, 1).row == vim.fn.screenpos(folding, 9, 1).row, "grid shows deep fold closed")
vim.cmd.normal({ "zo", bang = true })
assert(vim.fn.foldclosed(10) == -1, "native zo opens it")
api.nvim_win_set_cursor(folding, { 3, 0 })
vim.cmd.normal({ "zc", bang = true })
assert(vim.fn.foldclosedend(19) == 21 and vim.fn.foldclosed(22) == -1, "sibling is outside parent fold")
manual_fold_unchanged()

igneous.setup({ enabled = false })
assert(vim.fn.foldclosed(10) == 3, "disabling display leaves a user-selected native fold closed")
igneous.teardown()
assert(vim.fn.foldclosed(10) == 3, "teardown does not clear user-selected folding")
manual_fold_unchanged()
assert(api.nvim_buf_get_changedtick(buf) == tick and not vim.bo[buf].modified)
assert(vim.deep_equal(vim.fn.undotree(), undo))
assert(vim.deep_equal(api.nvim_buf_get_lines(buf, 0, -1, false), lines))

vim.wo.foldenable = false
assert(vim.fn.foldclosed(10) == -1, "native foldenable independently disables fold display")
vim.wo.foldenable = true
vim.cmd.normal({ "zR", bang = true })
api.nvim_buf_set_lines(buf, 8, 9, false, { "Ordinary text replaces heading." })
assert(vim.fn.foldlevel(9) == 2 and vim.fn.foldlevel(12) == 2, "an edit updates the heading index")

local other = api.nvim_create_buf(true, false)
vim.wo.foldmethod = "manual"
api.nvim_win_set_buf(folding, other)
vim.bo[other].filetype = "markdown"
api.nvim_buf_set_lines(other, 0, -1, false, { "# Small", "body" })
vim.wo.foldexpr = "v:lua.require'igneous'.foldexpr()"
vim.wo.foldmethod = "manual"
local parser = vim.treesitter.get_string_parser
local parses = 0
rawset(vim.treesitter, "get_string_parser", function(...)
  parses = parses + 1
  return parser(...)
end)
vim.wo.foldmethod = "expr"
assert(
  vim.fn.foldlevel(2) == 1 and parses == 1,
  ("reuse a single snapshot for every line of the same revision (level=%d, parses=%d)"):format(
    vim.fn.foldlevel(2),
    parses
  )
)
api.nvim_buf_set_lines(other, 1, 2, false, { ("x"):rep(65536) })
assert(vim.fn.foldlevel(2) == 0 and parses == 1, "oversized buffers skip synchronous parsing")
rawset(vim.treesitter, "get_string_parser", function()
  error("fixture: missing Markdown parser")
end)
api.nvim_buf_set_lines(other, 1, 2, false, { "small again" })
assert(vim.fn.foldlevel(2) == 0, "missing Markdown parser leaves the file unfolded")
rawset(vim.treesitter, "get_string_parser", parser)
manual_fold_unchanged()
