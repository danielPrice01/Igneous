local repository, executable = arg[1], arg[2]
vim.opt.runtimepath:prepend(repository)
local igneous = require("igneous")
local notices = {}
rawset(vim, "notify", function(message)
  notices[#notices + 1] = message
end)

local workspace = vim.fn.getcwd()
vim.fn.writefile({ "# Initial" }, workspace .. "/initial.md")

igneous.setup({ backend = executable })
assert(vim.fn.exists(":IgneousRefresh") == 2)
assert(#notices == 0)
vim.cmd("IgneousRefresh")
assert(
  vim.wait(5000, function()
    return #notices == 1
  end),
  "first refresh did not finish"
)
assert(notices[1] == "Igneous: indexed 1 documents", notices[1])

vim.fn.writefile({ "# Another" }, workspace .. "/new.md")
vim.cmd("IgneousRefresh")
assert(
  vim.wait(5000, function()
    return #notices == 2
  end),
  "second refresh did not finish"
)
assert(notices[2] == "Igneous: indexed 2 documents", notices[2])

igneous.setup({ backend = false })
vim.cmd("IgneousRefresh")
assert(notices[3]:find("disabled", 1, true))
igneous.setup({ backend = workspace .. "/missing-backend" })
vim.cmd("IgneousRefresh")
assert(
  vim.wait(5000, function()
    return #notices == 4
  end),
  "missing executable was not reported"
)
assert(notices[4]:find("backend", 1, true))
vim.api.nvim_buf_set_lines(0, 0, -1, true, { "editing still works" })
assert(vim.api.nvim_get_current_line() == "editing still works")

local clients = {}
local deadlines = {}
local real_system = vim.system
local real_defer = vim.defer_fn
rawset(vim, "defer_fn", function(callback, delay)
  assert(delay == 10000)
  local timer = { closed = false }
  function timer:is_closing()
    return self.closed
  end
  function timer:close()
    self.closed = true
  end
  function timer:fire()
    self:close()
    callback()
  end
  deadlines[#deadlines + 1] = timer
  return timer
end)
rawset(vim, "system", function(_, options, on_exit)
  local client = { stdout = options.stdout, exit = on_exit, frames = {}, killed = false }
  clients[#clients + 1] = client
  return {
    write = function(_, frame)
      client.frames[#client.frames + 1] = vim.json.decode(frame)
    end,
    kill = function(_, signal)
      client.killed = signal
    end,
  }
end)

igneous.setup({ backend = "mock-backend" })
vim.cmd("IgneousRefresh")
assert(clients[1].frames[1].method == "initialize")
clients[1].stdout(nil, "{broken}\n")
assert(vim.wait(1000, function()
  return #notices == 5
end))
assert(clients[1].killed and notices[5]:find("invalid reply", 1, true))
assert(deadlines[1].closed)

vim.cmd("IgneousRefresh")
-- Do not invoke the child's exit callback: a hung child cannot own the deadline.
assert(deadlines[2], "refresh must own its deadline")
deadlines[2]:fire()
assert(clients[2].killed == 9 and notices[6]:find("timed out", 1, true))

vim.cmd("IgneousRefresh")
assert(clients[3].frames[1].method == "initialize", "expired refresh blocked a new scan")
clients[2].exit({ code = 1 })
igneous.teardown()
assert(vim.fn.exists(":IgneousRefresh") == 0)
assert(clients[3].killed == 9 and deadlines[3].closed)
clients[3].exit({ code = 1 })
vim.wait(20, function()
  return #notices > 6
end)
assert(#notices == 6)
rawset(vim, "system", real_system)
rawset(vim, "defer_fn", real_defer)
