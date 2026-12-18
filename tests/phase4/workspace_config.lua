local repository, executable = arg[1], arg[2]
vim.opt.runtimepath:prepend(repository)
local api = vim.api
---@type table
local uv = vim.uv
local igneous = require("igneous")
local backend = require("igneous.backend")
local base = vim.fn.getcwd()
for _, dir in ipairs({ ".igneous", "configured", "explicit", "inside" }) do
  assert(vim.fn.mkdir(dir) == 1)
end
vim.fn.writefile({ "# Vault" }, "vault.md")
vim.fn.writefile({ "# Excluded" }, "configured/skip.md")
vim.fn.writefile({ "# Start", "", "[read](target.md#here)" }, "configured/source.md")
vim.fn.writefile({ "# Target", "", "# Here" }, "configured/target.md")
vim.fn.writefile({ "# Explicit" }, "explicit/override.md")
local config = { "workspace: configured", "exclude: [skip.md]", "unknown: kept" }
vim.fn.writefile(config, "user config.yaml")
vim.env.IGNEOUS_CONFIG = vim.fs.joinpath(base, "user config.yaml")

local function live(root, documents)
  local expected = vim.fs.normalize(assert(uv.fs_realpath(root)), { expand_env = false })
  assert(
    vim.wait(5000, function()
      local status = backend.status()
      return status and status.root == expected and status.documents == documents
    end),
    "wrong live workspace: " .. vim.inspect(backend.status())
  )
end

igneous.setup({ backend = executable })
vim.cmd.IgneousRefresh()
live(vim.fs.joinpath(base, "configured"), 2)
vim.cmd.IgneousGraph()
assert(
  vim.wait(5000, function()
    return vim.bo.filetype == "igneous-graph"
  end),
  "graph did not open"
)
assert(vim.tbl_contains(api.nvim_buf_get_lines(0, 0, -1, true), "target.md"))
assert(not vim.tbl_contains(api.nvim_buf_get_lines(0, 0, -1, true), "skip.md"))
vim.cmd.close()
vim.cmd.edit("configured/source.md")
vim.bo.filetype = "markdown"
api.nvim_win_set_cursor(0, { 3, 1 })
vim.cmd.IgneousFollowLink()
assert(
  vim.wait(5000, function()
    return vim.fs.basename(api.nvim_buf_get_name(0)) == "target.md" and api.nvim_win_get_cursor(0)[1] == 3
  end),
  "configuration root was not used for link navigation"
)

vim.cmd.IgneousRefresh("explicit")
live(vim.fs.joinpath(base, "explicit"), 1)
assert(vim.deep_equal(vim.fn.readfile("user config.yaml"), config))

if vim.fn.has("unix") == 1 then
  local resolve = backend.resolve_workspace
  rawset(backend, "resolve_workspace", function(binary, start, done)
    resolve(binary, start, function(root, err, canonical)
      rawset(backend, "resolve_workspace", resolve)
      assert(root and canonical and not err)
      assert(uv.fs_rename("configured", "saved-configured"))
      assert(uv.fs_symlink("explicit", "configured"))
      done(root, err, canonical)
    end)
  end)
  vim.cmd.IgneousGraph()
  assert(
    vim.wait(5000, function()
      local _, _, err = igneous._status()
      return err and err:find("workspace changed after discovery", 1, true)
    end),
    "graph accepted a root retargeted after discovery"
  )
  assert(vim.bo.filetype ~= "igneous-graph")
  live(vim.fs.joinpath(base, "explicit"), 1)
  assert(uv.fs_unlink("configured"))
  assert(uv.fs_rename("saved-configured", "configured"))
end
igneous.teardown()
vim.env.IGNEOUS_CONFIG = nil

-- A root-only probe must keep the legacy cwd fallback and cap outstanding jobs.
local system = vim.system
local mock
rawset(vim, "system", function(_, options, exit)
  mock = { stdout = options.stdout, exit = exit }
  return { kill = function() end }
end)
local selected, problem
backend.resolve_workspace("old-backend", base, function(root)
  selected = root
end)
backend.resolve_workspace("old-backend", base, function(_, err)
  problem = err
end)
assert(problem and problem:find("already", 1, true), "root probes were not bounded")
mock.stdout(nil, '{"jsonrpc":"2.0","id":1,"result":{"version":1}}\n{"jsonrpc":"2.0","id":2,"result":null}\n')
mock.exit({ code = 0 })
assert(
  vim.wait(1000, function()
    return selected == vim.fs.normalize(base, { expand_env = false })
  end),
  "legacy backend failed to use the starting directory"
)
rawset(vim, "system", system)

igneous.setup({ backend = executable })
vim.cmd.cd("inside")
vim.cmd.IgneousRefresh()
live(base, 5)
igneous.teardown()
