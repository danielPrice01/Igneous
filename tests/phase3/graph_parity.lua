local repository, executable, fixture = arg[1], arg[2], vim.json.decode(arg[3])
vim.opt.runtimepath:prepend(repository)
local api = vim.api
local igneous = require("igneous")
igneous.setup({ backend = executable, graph_colors = false })

for _, mode in ipairs({ "ascii", "unicode" }) do
  vim.cmd.IgneousGraph(mode)
  assert(
    vim.wait(5000, function()
      return vim.bo.filetype == "igneous-graph"
    end),
    "Graph did not open in " .. mode
  )
  local arrow = mode == "ascii" and "  -> " or "  → "
  local expected = { ("Igneous graph (%d notes, %d links)"):format(#fixture.nodes, #fixture.edges), "" }
  if #fixture.nodes == 0 then
    expected[#expected + 1] = "(no notes)"
  end
  for _, path in ipairs(fixture.nodes) do
    expected[#expected + 1] = path
    local outgoing = 0
    for _, edge in ipairs(fixture.edges) do
      if edge.from == path then
        expected[#expected + 1] = arrow .. edge.to
        outgoing = outgoing + 1
      end
    end
    if outgoing == 0 then
      expected[#expected + 1] = "  (no outgoing links)"
    end
  end
  local actual = api.nvim_buf_get_lines(0, 0, -1, false)
  assert(vim.deep_equal(actual, expected), "Graph differs in " .. mode .. ": " .. vim.inspect(actual))
  vim.cmd.close()
end

igneous.teardown()
