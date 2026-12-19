local source = debug.getinfo(1, "S").source:sub(2)
local root = vim.fs.dirname(vim.fs.dirname(vim.fs.dirname(vim.fn.fnamemodify(source, ":p"))))
vim.opt.runtimepath:prepend(root)
local api = vim.api
local igneous = require("igneous")
local buf = api.nvim_get_current_buf()
vim.bo.filetype = "markdown"
igneous.setup({ backend = false, cli = false })
assert(vim.fn.exists(":IgneousMermaid") == 2, "missing Mermaid preview command")
local notice
rawset(vim, "notify", function(msg)
  notice = msg
end)
rawset(vim, "system", function()
  error("Mermaid must not launch a process")
end)
local function diagram(lines, row, expected)
  api.nvim_buf_set_lines(buf, 0, -1, true, lines)
  api.nvim_win_set_cursor(0, { row, 0 })
  local tick = api.nvim_buf_get_changedtick(buf)
  local cursor = api.nvim_win_get_cursor(0)
  notice = nil
  vim.cmd.IgneousMermaid()
  if expected then
    assert(api.nvim_get_current_buf() ~= buf, notice)
    assert(vim.bo.buftype == "nofile" and not vim.bo.modifiable and not vim.bo.modeline)
    local actual = api.nvim_buf_get_lines(0, 0, -1, true)
    assert(vim.deep_equal(actual, expected), vim.inspect(actual))
    vim.cmd.close()
  else
    assert(notice and api.nvim_get_current_buf() == buf, "expected literal source fallback")
  end
  assert(api.nvim_buf_get_changedtick(buf) == tick and vim.deep_equal(api.nvim_win_get_cursor(0), cursor))
  assert(vim.deep_equal(api.nvim_buf_get_lines(buf, 0, -1, true), lines))
end
local fence = "```mermaid"
local close = "```"
local valid = { fence, "flowchart LR", "A[Input] --> B{Ready} --> C(Done)", "B --> D[再試行]", "D --> A", close }
diagram(valid, 3, { "[Input] --> {Ready} --> (Done)", "{Ready} --> [再試行]", "[再試行] --> [Input]" })
diagram({ "~~~mermaid", "graph RL", "a-->b;", "~~~" }, 1, { "[b] <-- [a]" })
diagram({ fence, "graph TD", "A-->B", close }, 4, { "[A]", " |", " v", "[B]" })
diagram({ fence, "flowchart BT", "A-->B", close }, 3, { "[B]", " ^", " |", "[A]" })
for _, bad in ipairs({
  'click A "javascript:alert(1)"',
  "%%{init: {'securityLevel':'loose'}}%%",
  "A[<script>bad</script>] --> B",
  "A -->",
  "A --> A[conflicting]",
  "A -- X --> B",
  ("A-->"):rep(65) .. "B",
}) do
  diagram({ fence, "graph LR", "A[First] --> B", bad, close }, 3)
end
diagram({ fence, "sequenceDiagram", "A-->B", close }, 3)
diagram({ fence, "flowchart LR", "A-->B" }, 3)
diagram({ "```lua", "graph LR", "A-->B", close }, 3)
diagram({ "---", fence, "graph LR", "A-->B", close, "---" }, 4)
diagram(vim.list_extend({ "outside" }, valid), 1)
local parser = vim.treesitter.get_string_parser
rawset(vim.treesitter, "get_string_parser", function()
  error("missing")
end)
diagram(valid, 4)
rawset(vim.treesitter, "get_string_parser", parser)
igneous.setup({ enabled = false })
diagram(valid, 2)
igneous.setup({ backend = false, cli = false })
vim.cmd.IgneousMermaid()
local scratch = api.nvim_get_current_buf()
assert(scratch ~= buf)
igneous.teardown()
assert(not api.nvim_buf_is_valid(scratch) and vim.fn.exists(":IgneousMermaid") == 0)
