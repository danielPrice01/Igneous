local repository, executable = arg[1], arg[2]
vim.opt.runtimepath:prepend(repository)
local backend = require("igneous.backend")
local uv = vim.uv --[[@as table]]
local root = vim.fn.getcwd()
local canonical_root = vim.fs.normalize(assert(uv.fs_realpath(root)), { expand_env = false })
local done = {}
local background_errors = {}

local function refresh(binary, workspace)
  backend.refresh(binary, workspace or root, function(documents, err)
    done[#done + 1] = { documents = documents, err = err }
  end, function(err)
    background_errors[#background_errors + 1] = err
  end)
end

local function status_when(predicate)
  local status
  assert(
    vim.wait(5000, function()
      status = backend.status()
      return status and predicate(status)
    end),
    vim.inspect(status)
  )
  return status
end

local function wait_for_done(n)
  assert(
    vim.wait(5000, function()
      return #done == n
    end),
    vim.inspect(done)
  )
  return done[n]
end

refresh(executable)
assert(wait_for_done(1).documents == 0)
assert(status_when(function(status)
  return status.root == canonical_root and status.documents == 0 and not status.stale
end).revision == 1)

local note, temporary = root .. "/initial.md", root .. "/save.tmp"
vim.fn.writefile({ "---", "title: Initial", "---" }, note)
local created = status_when(function(status)
  return status.documents == 1
end)
vim.fn.writefile({ "---", "title: Edited", "---" }, temporary)
assert(uv.fs_rename(temporary, note))
local edited = status_when(function(status)
  return status.documents == 1 and status.revision > created.revision
end)
vim.fn.writefile({ "---", "title: Replaced", "---" }, temporary)
assert(not vim.wait(1200, function()
  return backend.status().revision ~= edited.revision
end))
assert(uv.fs_rename(temporary, note))
local replaced = status_when(function(status)
  return status.documents == 1 and status.revision > edited.revision
end)
local renamed = root .. "/renamed.md"
assert(backend.contains("initial.md") == nil)
status_when(function()
  return backend.contains("initial.md") == true and backend.contains("renamed.md") == false
end)
assert(uv.fs_rename(note, renamed))
status_when(function(status)
  return status.documents == 1
    and status.revision > replaced.revision
    and backend.contains("initial.md") == false
    and backend.contains("renamed.md") == true
end)
assert(uv.fs_unlink(renamed))
status_when(function(status)
  return status.documents == 0
end)
assert(#done == 1)
backend.stop()
assert(backend.status() == nil)

-- Keep the polls real; drive request and shutdown deadlines explicitly.
local real_defer = vim.defer_fn
local deadlines = {}
rawset(vim, "defer_fn", function(callback, delay)
  if delay == 500 then
    return real_defer(callback, delay)
  end
  local timer = { closed = false, fire = callback }
  function timer:is_closing()
    return self.closed
  end
  function timer:close()
    self.closed = true
  end
  deadlines[#deadlines + 1] = timer
  return timer
end)
local clients = {}
rawset(vim, "system", function(_, options, on_exit)
  local client = { frames = {}, exit = on_exit, stdout = options.stdout }
  function client:reply(result)
    local id = assert(self.frames[#self.frames]).id
    self.stdout(nil, vim.json.encode({ jsonrpc = "2.0", id = id, result = result }) .. "\n")
  end
  clients[#clients + 1] = client
  return {
    write = function(_, frame)
      if frame then
        client.frames[#client.frames + 1] = vim.json.decode(frame)
      else
        client.stdin_closed = true
      end
    end,
    kill = function(_, signal)
      client.killed = signal
    end,
  }
end)

local function handshake(client)
  client:reply({ version = 1, methods = { "shutdown", "workspace/refresh", "workspace/watch" } })
  assert(vim.wait(1000, function()
    return #client.frames == 2
  end))
  assert(client.frames[2].method == "workspace/watch")
  client:reply({ documents = 1, revision = 1, stale = false })
end

local mock = "mock-backend"
refresh(mock)
local first = assert(clients[1])
handshake(first)
assert(wait_for_done(2).documents == 1)
first.exit({ code = 1 })
assert(vim.wait(1000, function()
  return backend.status() == nil
end))
assert(#background_errors == 1 and background_errors[1]:find("exited", 1, true))

refresh(mock)
local second = assert(clients[2])
handshake(second)
assert(wait_for_done(3).documents == 1)
local completed_deadline = assert(deadlines[#deadlines])
assert(vim.wait(2500, function()
  return #second.frames == 3 -- Hang a background poll.
end))
assert(second.frames[3].method == "workspace/watch")
completed_deadline.fire()
assert(not second.killed and backend.status().documents == 1)
refresh(mock) -- Queue a user refresh while the hung poll still owns the pipe.
local timeout = assert(deadlines[#deadlines])
timeout.fire()
assert(second.killed == 9 and timeout.closed)
assert(wait_for_done(4).err:find("timed out", 1, true))
assert(#background_errors == 2 and background_errors[2]:find("timed out", 1, true))
assert(backend.status() == nil)

refresh(mock)
local third = assert(clients[3])
assert(third.frames[1].id == 1)
third:reply({ version = 1, methods = { "workspace/watch" } })
backend.stop() -- Ignore both a queued read and a late exit from an old process.
local shutdown_deadline = assert(deadlines[#deadlines])
assert(third.stdin_closed and not third.killed and not shutdown_deadline.closed)
second.exit({ code = 1 })
third.exit({ code = 1 })
assert(not vim.wait(30, function()
  return #done ~= 4
end))
assert(shutdown_deadline.closed and not third.killed and #background_errors == 2)
assert(backend.status() == nil)

-- An older version-1 backend still supports the documented one-shot refresh.
refresh(mock)
local legacy = assert(clients[4])
legacy:reply({ version = 1, methods = { "shutdown", "workspace/refresh" } })
assert(vim.wait(1000, function()
  return #legacy.frames == 2
end))
assert(legacy.frames[2].method == "workspace/refresh")
legacy:reply({ documents = 2 })
assert(vim.wait(1000, function()
  return #legacy.frames == 3
end))
assert(legacy.frames[3].method == "shutdown")
legacy:reply(vim.NIL)
legacy.exit({ code = 0 })
assert(wait_for_done(5).documents == 2)
assert(backend.status() == nil)

refresh(mock)
local previous_root = assert(clients[5])
handshake(previous_root)
assert(wait_for_done(6).documents == 1)
refresh(mock, root .. "/another")
local new_root = assert(clients[6])
assert(previous_root.stdin_closed and not previous_root.killed)
local root_switch_deadline = assert(deadlines[#deadlines - 1])
root_switch_deadline.fire()
assert(previous_root.killed == 9)
handshake(new_root)
assert(wait_for_done(7).documents == 1)
vim.api.nvim_exec_autocmds("VimLeavePre", {})
assert(new_root.stdin_closed and not new_root.killed)
new_root.exit({ code = 0 })
previous_root.exit({ code = 1 })
assert(not vim.wait(30, function()
  return #done ~= 7 or #background_errors ~= 2
end))
assert(backend.status() == nil)

refresh(mock)
local stale_client = assert(clients[7])
handshake(stale_client)
assert(wait_for_done(8).documents == 1)
for request = 3, 5 do
  assert(vim.wait(2500, function()
    return #stale_client.frames == request
  end))
  stale_client:reply({ documents = 1, revision = 1, stale = request < 5 })
  assert(
    vim.wait(1000, function()
      return backend.status().stale == (request < 5) and #background_errors == 3
    end),
    "the live index did not report the stale snapshot"
  )
end
assert(#background_errors == 3 and background_errors[3]:find("stale", 1, true))
backend.stop()
stale_client.exit({ code = 0 })
