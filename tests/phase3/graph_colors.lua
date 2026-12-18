local root = arg[1]
vim.opt.runtimepath:prepend(root)
local api = vim.api
local view = require("igneous.graph")
local source_window = api.nvim_get_current_win()

local graph = {
  nodes = { "a.md", "b.md", "c.md", "plain.md" },
  edges = { { from = "a.md", to = "b.md" } },
  labels = { ["a.md"] = "architecture", ["b.md"] = "systems", ["c.md"] = "architecture" },
}

local function show(color)
  assert(view.open(graph, "ascii", source_window, color))
  local buf = api.nvim_get_current_buf()
  local text = api.nvim_buf_get_lines(buf, 0, -1, false)
  local namespace = assert(api.nvim_get_namespaces()["igneous.graph.labels"])
  local groups = {}
  for _, mark in ipairs(api.nvim_buf_get_extmarks(buf, namespace, 0, -1, { details = true })) do
    groups[text[mark[2] + 1]] = mark[4].hl_group
  end
  return buf, text, groups
end

local buf, _, groups = show(true)
assert(groups["a.md [architecture]"] == groups["c.md [architecture]"])
assert(groups["a.md [architecture]"] == groups["  architecture"])
assert(groups["b.md [systems]"] == groups["  systems"])
assert(groups["a.md [architecture]"] ~= groups["b.md [systems]"])
assert(not groups["plain.md"])
local group = assert(groups["a.md [architecture]"])
api.nvim_set_hl(0, group, { fg = 0x123456 })
vim.cmd.colorscheme("habamax")
assert(api.nvim_get_hl(0, { name = group, link = false }).fg ~= 0x123456)
local marks =
  api.nvim_buf_get_extmarks(buf, api.nvim_get_namespaces()["igneous.graph.labels"], 0, -1, { details = true })
assert(marks[1][4].hl_group == group, "ColorScheme changed the assigned label group")
vim.cmd.close()

graph.nodes = { "plain.md", "c.md", "b.md", "a.md" }
local _, reordered, reordered_groups = show(true)
assert(vim.deep_equal(reordered_groups, groups), "reordering changed the label colors")
assert(vim.deep_equal(vim.list_slice(reordered, #reordered - 2), { "Label legend:", "  architecture", "  systems" }))
vim.cmd.close()

local _, plain, plain_groups = show(false)
assert(next(plain_groups) == nil)
assert(vim.deep_equal(plain, reordered), "disabling colors removed label text")
vim.cmd.close()
