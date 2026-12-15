local repository, executable = arg[1], arg[2]
vim.opt.runtimepath:prepend(repository)
local api = vim.api
local igneous = require("igneous")

vim.fn.writefile({ "---", "tags: [paper]", "---", "[to B](b.md)" }, "a space.md")
vim.fn.writefile({ "[to C](c.md)" }, "b.md")
vim.fn.writefile({ "[to A](<a space.md>) [too far](far.md)" }, "c.md")
vim.fn.writefile({ "# Far" }, "far.md")
vim.fn.writefile({ "# Isolated" }, "風.md")
local source_name = vim.fn.filereadable("A SPACE.MD") == 1 and "A SPACE.MD" or "a space.md"
vim.cmd.edit({ args = { source_name } })
igneous.setup({ backend = executable })
assert(vim.fn.exists(":IgneousLocalGraph") == 2, "Local graph command missing")

local function expect_graph(title)
  assert(
    vim.wait(5000, function()
      return vim.bo.filetype == "igneous-graph" and api.nvim_buf_get_lines(0, 0, 1, false)[1] == title
    end),
    "Expected " .. title
  )
  return api.nvim_buf_get_lines(0, 0, -1, false)
end

vim.cmd.IgneousLocalGraph("ascii")
local lines = expect_graph("Igneous local graph (3 notes, 3 links)")
assert(vim.tbl_contains(lines, "Center: a space.md"))
assert(vim.tbl_contains(lines, "  -> c.md"), "Edge between neighbors was omitted")
assert(not table.concat(lines, "\n"):find("far.md", 1, true), "Second-hop note was retained")
vim.cmd.close()

-- Rename the buffer after dispatch but before the real graph reply is delivered.
local backend = require("igneous.backend")
local fetch_graph = backend.graph
local delivered, source_buf = false, api.nvim_get_current_buf()
rawset(backend, "graph", function(exe, root, query, done, background_error)
  fetch_graph(exe, root, query, function(...)
    done(...)
    delivered = true
  end, background_error)
  api.nvim_buf_set_name(source_buf, "renamed.md")
end)
vim.cmd.IgneousLocalGraph()
assert(vim.wait(5000, function()
  return delivered
end))
assert(api.nvim_get_current_buf() == source_buf, "Opened a graph for the previous buffer name")
rawset(backend, "graph", fetch_graph)
api.nvim_buf_set_name(source_buf, source_name)

local function error_contains(text)
  local _, _, err = igneous._status()
  return err and err:find(text, 1, true) ~= nil
end
vim.cmd([=[IgneousLocalGraph {"exclude":["paper"]}]=])
assert(vim.wait(5000, function()
  return error_contains("center is not in the filtered workspace")
end))
assert(vim.bo.filetype ~= "igneous-graph")

vim.cmd.IgneousGraph()
lines = expect_graph("Igneous graph (5 notes, 4 links)")
local global = api.nvim_get_current_buf()
local link_row = vim.fn.index(lines, "  → b.md") + 1
assert(link_row > 0)
api.nvim_win_set_cursor(0, { link_row, 0 })
vim.cmd.IgneousLocalGraph()
assert(vim.tbl_contains(expect_graph("Igneous local graph (3 notes, 3 links)"), "Center: b.md"))
vim.cmd.close()
assert(api.nvim_get_current_buf() == global and api.nvim_win_get_cursor(0)[1] == link_row)

local selected
for row, line in ipairs(lines) do
  if line == "風.md" then
    selected = row
    break
  end
end
api.nvim_win_set_cursor(0, { assert(selected), 0 })
-- A graph selection belongs to the workspace that produced the split.
assert(vim.fn.mkdir("other") == 1)
vim.cmd.lcd("other")
vim.cmd.IgneousLocalGraph()
lines = expect_graph("Igneous local graph (1 notes, 0 links)")
assert(vim.tbl_contains(lines, "Center: 風.md"))
vim.cmd.close()
vim.cmd.close()
vim.cmd.lcd("other")
vim.cmd.IgneousLocalGraph()
assert(vim.wait(5000, function()
  return error_contains("current note is outside the working-directory workspace")
end))
igneous.teardown()
assert(vim.fn.exists(":IgneousLocalGraph") == 0)
