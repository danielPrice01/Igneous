local repository, executable = arg[1], arg[2]
vim.opt.runtimepath:prepend(repository)
local api = vim.api
local uv = vim.uv --[[@as table]]
local igneous = require("igneous")
local backend = require("igneous.backend")
local system = vim.system
local workers = {}
-- Observe worker exits separately from short-lived workspace discovery probes.
rawset(vim, "system", function(command, options, callback)
  if options.stdin ~= true then
    return system(command, options, callback)
  end
  local worker = { exited = false }
  workers[#workers + 1] = worker
  return system(command, options, function(result)
    worker.exited = true
    callback(result)
  end)
end)

local base = vim.fn.getcwd()
local alpha = vim.fs.joinpath(base, "workspace alpha")
local beta = vim.fs.joinpath(base, "workspace beta")
assert(vim.fn.mkdir(alpha) == 1 and vim.fn.mkdir(beta) == 1)
assert(vim.fn.mkdir(vim.fs.joinpath(alpha, ".igneous")) == 1)
assert(vim.fn.mkdir(vim.fs.joinpath(beta, ".igneous")) == 1)
vim.fn.writefile({ "# Alpha", "", "[Alpha](alpha.md)" }, vim.fs.joinpath(alpha, "same.md"))
vim.fn.writefile({ "# Beta", "", "[Beta](beta.md)" }, vim.fs.joinpath(beta, "same.md"))
vim.fn.writefile({ "# Alpha only" }, vim.fs.joinpath(alpha, "alpha.md"))
vim.fn.writefile({ "# Beta only" }, vim.fs.joinpath(beta, "beta.md"))
vim.cmd.cd({ args = { alpha }, magic = { file = false, bar = false } })
igneous.setup({ backend = executable })

local function graph(path, other)
  vim.cmd.IgneousGraph()
  assert(
    vim.wait(5000, function()
      return vim.bo.filetype == "igneous-graph"
    end),
    "graph did not open"
  )
  local buf = api.nvim_get_current_buf()
  local lines = api.nvim_buf_get_lines(buf, 0, -1, true)
  assert(vim.tbl_contains(lines, path) and not vim.tbl_contains(lines, other), "graph showed another workspace")
  return buf
end

local function live(root)
  local expected = vim.fs.normalize(assert(uv.fs_realpath(root)), { expand_env = false })
  assert(
    vim.wait(5000, function()
      local status = backend.status()
      return status and status.root == expected
    end),
    "wrong active workspace: " .. vim.inspect(backend.status())
  )
end

local function open_same(graph_buffer, title)
  for row, line in ipairs(api.nvim_buf_get_lines(graph_buffer, 0, -1, true)) do
    if line == "same.md" then
      api.nvim_win_set_cursor(0, { row, 0 })
      vim.cmd.IgneousGraphOpen()
      assert(
        vim.wait(5000, function()
          return api.nvim_get_current_buf() ~= graph_buffer and api.nvim_get_current_line() == title
        end),
        "opened same.md from the wrong workspace"
      )
      vim.cmd.close()
      assert(api.nvim_get_current_buf() == graph_buffer)
      return
    end
  end
  error("same.md is missing from its graph")
end

local alpha_graph = graph("alpha.md", "beta.md")
live(alpha)
assert(vim.wait(5000, function()
  return backend.contains("alpha.md") == true
end))
vim.cmd.IgneousRefresh({ args = { beta } })
live(beta)
assert(backend.contains("alpha.md") ~= true, "workspace switch reused a previous membership entry")
assert(
  vim.wait(5000, function()
    return #workers == 2 and workers[1].exited and not workers[2].exited
  end),
  "the previous workspace worker did not exit"
)
open_same(alpha_graph, "# Alpha")
vim.cmd.close()
live(beta)

vim.fn.writefile({ "# New in Alpha" }, vim.fs.joinpath(alpha, "alpha-new.md"))
vim.fn.writefile({ "# New in Beta" }, vim.fs.joinpath(beta, "beta-new.md"))
assert(
  vim.wait(5000, function()
    return backend.contains("alpha-new.md") == false and backend.contains("beta-new.md") == true
  end),
  "the active backend mixed membership across workspaces"
)

vim.cmd.cd({ args = { beta }, magic = { file = false, bar = false } })
local beta_graph = graph("beta.md", "alpha.md")
live(beta)
open_same(beta_graph, "# Beta")
vim.cmd.close()
vim.cmd.IgneousRefresh({ args = { alpha } })
live(alpha)
assert(
  vim.wait(5000, function()
    return backend.contains("alpha-new.md") == true and backend.contains("beta-new.md") == false
  end),
  "switching back used the previous workspace membership"
)

igneous.teardown()
assert(backend.status() == nil and backend.contains("same.md") == nil)
assert(
  vim.wait(5000, function()
    return #workers == 3 and workers[2].exited and workers[3].exited
  end),
  "teardown left an owned worker running"
)
rawset(vim, "system", system)
