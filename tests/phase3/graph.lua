local repository, executable = arg[1], arg[2]
vim.opt.runtimepath:prepend(repository)
local api = vim.api
local igneous = require("igneous")

vim.fn.writefile({ "---", "tags: [systems, paper]", "---", "# A", "", "[to B](b.md) [again](b.md)" }, "a.md")
vim.fn.writefile({ "---", "tags: [paper, archived]", "---", "# B", "", "[to A](a.md)" }, "b.md")
vim.fn.writefile({ "---", "tags: [paper, systems]", "---", "# Isolated" }, "風.md")
vim.cmd.edit("a.md")
local source_window = api.nvim_get_current_win()
local source = api.nvim_get_current_buf()
local original = api.nvim_buf_get_lines(source, 0, -1, false)

igneous.setup({ backend = executable })
assert(vim.fn.exists(":IgneousGraph") == 2, "Graph command not registered")
assert(not package.loaded["igneous.graph"], "Graph module loads before it is used")
vim.cmd.IgneousGraph("invalid")
assert(not package.loaded["igneous.backend"], "Invalid arguments started the backend")

local function graph(mode, arrow, extra)
  if mode then
    vim.cmd.IgneousGraph(mode)
  else
    vim.cmd.IgneousGraph()
  end
  assert(
    vim.wait(5000, function()
      return vim.bo.filetype == "igneous-graph"
    end),
    "Graph did not open"
  )
  local window, buf = api.nvim_get_current_win(), api.nvim_get_current_buf()
  assert(window ~= source_window and buf ~= source)
  assert(vim.bo.buftype == "nofile" and vim.bo.readonly and not vim.bo.modifiable)
  local expected = {
    ("Igneous graph (%d notes, 2 links)"):format(extra and 4 or 3),
    "",
    "a.md [paper]",
    "  " .. arrow .. " b.md",
    "b.md [archived]",
    "  " .. arrow .. " a.md",
    "風.md [paper]",
    "  (no outgoing links)",
    "",
    "Label legend:",
    "  archived",
    "  paper",
  }
  if extra then
    table.insert(expected, 7, "new.md")
    table.insert(expected, 8, "  (no outgoing links)")
  end
  assert(vim.deep_equal(api.nvim_buf_get_lines(buf, 0, -1, false), expected))
  assert(vim.deep_equal(api.nvim_buf_get_lines(source, 0, -1, false), original))
  return window, buf
end

local window, buf = graph("ascii", "->")
vim.cmd.close()
assert(not api.nvim_buf_is_valid(buf) and not api.nvim_win_is_valid(window))
vim.fn.writefile({ "# Added while the backend stays active" }, "new.md")
window, buf = graph(nil, "→", true)
local reentered = false
api.nvim_create_autocmd("BufWinLeave", {
  buffer = buf,
  once = true,
  callback = function()
    reentered = true
    igneous.teardown()
  end,
})
igneous.teardown()
assert(
  vim.wait(1000, function()
    return reentered
  end),
  "Graph teardown did not exercise BufWinLeave"
)
assert(vim.fn.exists(":IgneousGraph") == 0)
assert(not api.nvim_buf_is_valid(buf) and not api.nvim_win_is_valid(window))
assert(api.nvim_get_current_win() == source_window)

igneous.setup({ backend = executable, graph_colors = false })
vim.cmd([=[IgneousGraph ascii {"all":["paper"],"any":["systems"],"exclude":["archived"]}]=])
assert(
  vim.wait(5000, function()
    return vim.bo.filetype == "igneous-graph"
  end),
  "Filtered graph did not open"
)
assert(vim.deep_equal(api.nvim_buf_get_lines(0, 0, -1, false), {
  "Igneous graph (2 notes, 0 links)",
  "",
  "a.md [paper]",
  "  (no outgoing links)",
  "風.md [paper]",
  "  (no outgoing links)",
  "",
  "Label legend:",
  "  paper",
}))
local colors = assert(api.nvim_get_namespaces()["igneous.graph.labels"])
assert(#api.nvim_buf_get_extmarks(0, colors, 0, -1, {}) == 0)
vim.cmd.close()
vim.cmd([=[IgneousGraph {"all":["missing"]}]=])
assert(vim.wait(5000, function()
  return vim.bo.filetype == "igneous-graph"
end))
assert(
  vim.deep_equal(api.nvim_buf_get_lines(0, 0, -1, false), { "Igneous graph (0 notes, 0 links)", "", "(no notes)" })
)
vim.cmd.close()
graph(nil, "→", true) -- Omission clears all filters.
igneous.teardown()
assert(vim.wait(1000, function()
  return api.nvim_get_current_win() == source_window
end))

igneous.setup({ backend = executable })
local closing_win, closing_buf = graph(nil, "→", true)
api.nvim_create_autocmd("BufWinLeave", {
  buffer = closing_buf,
  once = true,
  callback = igneous.teardown,
})
local closed, close_error = pcall(vim.cmd.close)
assert(closed, close_error)
assert(not api.nvim_buf_is_valid(closing_buf) and not api.nvim_win_is_valid(closing_win))

igneous.setup({ backend = executable })
local interrupted
api.nvim_create_autocmd("BufWinEnter", {
  callback = function(event)
    if vim.bo[event.buf].filetype == "igneous-graph" then
      interrupted = event.buf
      igneous.teardown()
      return true
    end
  end,
})
vim.cmd.IgneousGraph()
assert(
  vim.wait(5000, function()
    return interrupted ~= nil
  end),
  "Graph never reached BufWinEnter"
)
assert(vim.fn.exists(":IgneousGraph") == 0)
assert(not api.nvim_buf_is_valid(interrupted), "Reentrant teardown left a graph buffer")
assert(api.nvim_get_current_win() == source_window)

-- The unlabeled graph fits in one frame when the optional label map does not.
assert(vim.fn.mkdir("large labels") == 1)
local long_label = ("a"):rep(60 * 1024)
for index = 1, 18 do
  vim.fn.writefile({ "---", "tags: [keep, " .. long_label .. "]", "---" }, ("large labels/%02d.md"):format(index))
end
vim.fn.writefile({ "# Filtered out" }, "large labels/other.md")
vim.cmd.lcd("large labels")
igneous.setup({ backend = executable })
vim.cmd([=[IgneousGraph {"all":["keep"]}]=])
assert(
  vim.wait(5000, function()
    return vim.bo.filetype == "igneous-graph"
  end),
  "Graph did not fall back to an unlabeled reply"
)
assert(api.nvim_buf_get_lines(0, 0, 1, false)[1] == "Igneous graph (18 notes, 0 links)")
assert(api.nvim_buf_get_lines(0, 2, 3, false)[1] == "01.md")
igneous.teardown()
