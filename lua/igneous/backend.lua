local M = {}
local active
local probes = {}
local limit = 1048576
local poll_interval = 500
local path_limit = 16

local function close(timer)
  if timer and not timer:is_closing() then
    timer:close()
  end
end

local function complete(state, documents, err)
  local done = state.done
  state.done = nil
  if done then
    done(documents, err)
  end
end

local function complete_graph(state, graph, err)
  local done = state.graph_done
  state.graph_done = nil
  state.graph_without_labels = nil
  if done then
    done(graph, err)
  end
end

local function finish_link_request(state, result, err)
  local request = state.link_request
  state.link_request = nil
  if request then
    request.done(result, err)
  end
end

local function release(state)
  if active ~= state then
    return false
  end
  active = nil
  close(state.deadline)
  close(state.poll)
  vim.api.nvim_del_autocmd(state.exit_autocmd)
  return true
end

local function kill(state)
  if not state.exited then
    pcall(state.process.kill, state.process, 9)
  end
end

local function fail(state, err)
  if release(state) then
    kill(state)
    if state.status and state.on_background_error and not state.graph_done and not state.link_request then
      state.on_background_error(err)
    end
    complete(state, nil, err)
    complete_graph(state, nil, err)
    finish_link_request(state, nil, err)
  end
end

local function encode_request(id, method, params)
  return vim.json.encode({
    jsonrpc = "2.0",
    id = id,
    method = method,
    params = params,
  })
end

local function send(state, method, params)
  state.id = state.id + 1
  state.pending = method
  local encoded, frame = pcall(encode_request, state.id, method, params)
  if not encoded or #frame > limit or not pcall(state.process.write, state.process, frame .. "\n") then
    fail(state, "could not send backend request: " .. method)
    return
  end
  local id = state.id
  state.deadline = vim.defer_fn(function()
    if state.id == id and state.pending == method then
      fail(state, "backend request timed out: " .. method)
    end
  end, 10000)
end

local function normalize_root(path)
  return vim.fs.normalize(path, { expand_env = false })
end

local function resolved_root(result, requested)
  if type(result.root) == "string" and not result.root:find("\0", 1, true) then
    local absolute
    if vim.fn.has("win32") == 1 then
      absolute = result.root:match("^%a:[/\\]")
    else
      absolute = result.root:sub(1, 1) == "/"
    end
    if absolute then
      return normalize_root(result.root), true
    end
  end
  if result.root == nil and (not vim.env.IGNEOUS_CONFIG or vim.env.IGNEOUS_CONFIG == "") then
    -- Older backends used the supplied directory directly.
    return requested, false
  end
  return nil
end

--- Resolve a default workspace without switching or scanning the live index.
function M.resolve_workspace(executable, start_dir, done)
  if next(probes) then
    done(nil, "workspace resolution is already running")
    return
  end
  start_dir = normalize_root(start_dir)
  local key = {}
  local ok, initialize = pcall(encode_request, 1, "initialize", {
    versions = { 1 },
    root = start_dir,
    discover = true,
  })
  if not ok or #initialize > limit then
    done(nil, "could not encode workspace directory")
    return
  end
  local stdout, invalid = "", false
  local started, process = pcall(
    vim.system,
    { executable },
    {
      stdin = initialize .. "\n" .. encode_request(2, "shutdown", vim.empty_dict()) .. "\n",
      timeout = 10000,
      stderr = false,
      stdout = function(err, data)
        if err or (data and #stdout + #data > limit + 1) then
          invalid = true
        elseif data and not invalid then
          stdout = stdout .. data
        end
      end,
    },
    vim.schedule_wrap(function(exit)
      if not probes[key] then
        return
      end
      probes[key] = nil
      if invalid or exit.code ~= 0 then
        done(nil, "could not resolve the workspace with the backend")
        return
      end
      local first, second = stdout:match("^([^\n]+)\n([^\n]*)")
      local decoded, message = pcall(vim.json.decode, first or "")
      if not decoded or type(message) ~= "table" or message.jsonrpc ~= "2.0" or message.id ~= 1 then
        done(nil, "backend sent an invalid workspace reply")
      elseif type(message.error) == "table" and type(message.error.message) == "string" then
        done(nil, vim.fn.strtrans(message.error.message))
      elseif type(message.result) == "table" and message.result.version == 1 then
        local decoded_shutdown, shutdown = pcall(vim.json.decode, second or "")
        if
          not decoded_shutdown
          or type(shutdown) ~= "table"
          or shutdown.jsonrpc ~= "2.0"
          or shutdown.id ~= 2
          or shutdown.result ~= vim.NIL
          or stdout ~= first .. "\n" .. second .. "\n"
        then
          done(nil, "backend sent an invalid workspace shutdown reply")
          return
        end
        local root, canonical = resolved_root(message.result, start_dir)
        done(root, root == nil and "backend could not resolve the configured workspace" or nil, canonical)
      else
        done(nil, "backend sent an incompatible workspace reply")
      end
    end)
  )
  if not started then
    done(nil, "could not start backend executable")
    return
  end
  probes[key] = process
end

local function watch(state)
  state.requested_paths = vim.deepcopy(state.paths)
  local params = #state.requested_paths == 0 and vim.empty_dict() or { paths = state.requested_paths }
  send(state, "workspace/watch", params)
end

local function refresh(state)
  close(state.poll)
  state.poll = nil
  send(state, "workspace/refresh", vim.empty_dict())
end

local function next_poll(state)
  if active == state and state.status and not state.pending then
    local timer
    timer = vim.defer_fn(function()
      if active == state and state.poll == timer then
        state.poll = nil
        watch(state)
      end
    end, poll_interval)
    state.poll = timer
  end
end

local follow_method = "workspace/followLink"
local completion_method = "workspace/completeLink"
local heading_method = "workspace/completeHeading"
local picker_method = "workspace/pick"
local link_operations = {
  [follow_method] = "following links",
  [completion_method] = "link completion",
  [heading_method] = "heading completion",
  [picker_method] = "workspace pickers",
}

local function send_link_request(state)
  local request = state.link_request
  if not vim.tbl_contains(state.methods, request.method) then
    finish_link_request(state, nil, "backend does not support " .. link_operations[request.method])
    next_poll(state)
    return
  end
  close(state.poll)
  state.poll = nil
  send(state, request.method, request.params)
end

local function natural(number)
  return type(number) == "number" and number >= 0 and number % 1 == 0
end

local function watch_reply(state, result)
  if not natural(result.revision) or result.revision == 0 or type(result.stale) ~= "boolean" then
    fail(state, "backend sent invalid workspace status")
    return
  end
  local requested = state.requested_paths
  local contains = result.contains
  if #requested > 0 then
    if type(contains) ~= "table" or #contains ~= #requested then
      fail(state, "backend sent invalid workspace membership")
      return
    end
    for i, path in ipairs(requested) do
      if type(contains[i]) ~= "boolean" then
        fail(state, "backend sent invalid workspace membership")
        return
      end
      if vim.tbl_contains(state.paths, path) then
        state.membership[path] = contains[i]
      end
    end
  end
  local previous = state.status
  local first = previous == nil
  state.status = { root = state.root, documents = result.documents, revision = result.revision, stale = result.stale }
  state.requested_paths = nil
  if result.stale and (not previous or not previous.stale) and state.on_background_error then
    state.on_background_error("workspace index is stale; the last successful snapshot is still available")
  end
  if first then
    complete(state, result.documents)
  elseif state.done then
    -- A manual refresh may have arrived while a status poll was in flight.
    refresh(state)
    return
  end
  if active == state and state.link_request and not state.pending then
    send_link_request(state)
    return
  end
  next_poll(state)
end

local function reply(state, frame)
  local ok, message = pcall(vim.json.decode, frame)
  if not ok or type(message) ~= "table" or message.jsonrpc ~= "2.0" or message.id ~= state.id or not state.pending then
    fail(state, "backend sent an invalid reply")
    return
  end

  local method = state.pending
  state.pending = nil
  close(state.deadline)
  state.deadline = nil
  if type(message.error) == "table" and type(message.error.message) == "string" then
    local err = vim.fn.strtrans(message.error.message)
    if method == "workspace/refresh" and state.status then
      complete(state, nil, err)
      next_poll(state)
    elseif method == "workspace/graph" and state.status then
      local fallback = state.graph_without_labels
      if message.error.code == -32005 and fallback then
        state.graph_without_labels = nil
        send(state, method, fallback)
      else
        complete_graph(state, nil, err)
        next_poll(state)
      end
    elseif link_operations[method] then
      finish_link_request(state, nil, err)
      next_poll(state)
    else
      fail(state, err)
    end
    return
  end

  local result = message.result
  if method == "initialize" and type(result) == "table" and result.version == 1 then
    local root = resolved_root(result, state.start_dir)
    if not root then
      fail(state, "backend could not resolve the configured workspace")
      return
    end
    if state.pinned and root ~= state.start_dir then
      fail(state, "the workspace changed before the backend could open it")
      return
    end
    state.root = root
    local methods = vim.islist(result.methods) and result.methods or {}
    state.methods = methods
    state.supports_graph = vim.tbl_contains(methods, "workspace/graph")
    state.supports_watch = vim.tbl_contains(methods, "workspace/watch")
    if type(result.capabilities) == "table" then
      state.supports_graph_labels = result.capabilities.graph_labels == true
      state.supports_graph_center = result.capabilities.graph_center == true
    end
    if state.link_request then
      send_link_request(state)
    elseif state.supports_watch then
      watch(state)
    else
      refresh(state)
    end
  elseif method == "shutdown" and result == vim.NIL then
    state.shutdown = true
    state.deadline = vim.defer_fn(function()
      fail(state, "backend shutdown timed out")
    end, 10000)
  elseif method == "workspace/graph" then
    if type(result) ~= "table" or not vim.islist(result.nodes) or not vim.islist(result.edges) then
      fail(state, "backend sent an invalid graph")
      return
    end
    complete_graph(state, result)
    next_poll(state)
  elseif link_operations[method] then
    if type(result) ~= "table" and not (method == follow_method and result == vim.NIL) then
      fail(state, "backend sent an invalid link result")
      return
    end
    finish_link_request(state, result)
    next_poll(state)
  elseif type(result) ~= "table" or not natural(result.documents) then
    fail(state, "backend sent an incompatible reply")
  elseif method == "workspace/watch" then
    watch_reply(state, result)
  elseif method == "workspace/refresh" then
    if state.status then
      complete(state, result.documents)
      next_poll(state)
    else
      state.documents = result.documents
      send(state, "shutdown", vim.empty_dict())
    end
  else
    fail(state, "backend sent an incompatible reply")
  end
end

local function drain(state)
  state.scheduled = false
  if state.read_error then
    fail(state, state.read_error)
    return
  end
  while active == state do
    local newline = state.buffer:find("\n", 1, true)
    if not newline then
      return
    end
    local frame = state.buffer:sub(1, newline - 1)
    state.buffer = state.buffer:sub(newline + 1)
    reply(state, frame)
  end
end

local function start(state)
  state.id, state.buffer, state.paths, state.membership = 0, "", {}, {}
  active = state
  local ok, process = pcall(vim.system, { state.executable }, {
    stdin = true,
    stderr = false,
    stdout = function(err, data)
      if active ~= state or state.read_error then
        return
      end
      if err then
        state.read_error = "could not read backend reply"
      elseif data then
        if #state.buffer + #data > limit + 1 then
          state.read_error = "backend reply exceeds byte limit"
        else
          state.buffer = state.buffer .. data
        end
      end
      if not state.scheduled then
        state.scheduled = true
        vim.schedule(function()
          drain(state)
        end)
      end
    end,
  }, function(result)
    state.exited = true
    vim.schedule(function()
      close(state.exit_deadline)
      if active ~= state then
        return
      end
      drain(state)
      if result.code == 0 and state.shutdown and state.buffer == "" then
        if release(state) then
          complete(state, state.documents)
        end
      else
        fail(state, "backend exited unexpectedly")
      end
    end)
  end)
  if not ok then
    active = nil
    complete(state, nil, "could not start backend executable")
    finish_link_request(state, nil, "could not start backend executable")
    return
  end
  state.process = process
  state.exit_autocmd = vim.api.nvim_create_autocmd("VimLeavePre", {
    desc = "Close the Igneous backend on editor exit",
    callback = M.stop,
  })
  send(state, "initialize", { versions = { 1 }, root = state.start_dir, discover = state.discover })
end

-- on_background_error, when supplied, reports one fatal failure of an established live session.
function M.refresh(executable, root, done, on_background_error, selection)
  root = normalize_root(root)
  local discover = selection == "discover"
  if active then
    if active.done or active.graph_done or active.link_request then
      done(nil, "backend already has a foreground request")
      return
    end
    if
      active.executable == executable
      and ((active.start_dir == root and active.discover == discover) or (not discover and active.root == root))
    then
      active.done = done
      active.on_background_error = on_background_error or active.on_background_error
      if not active.pending then
        if active.supports_watch and not active.status then
          watch(active)
        else
          refresh(active)
        end
      end
      return
    end
    M.stop()
  end
  start({
    executable = executable,
    start_dir = root,
    discover = discover,
    pinned = selection == "pinned",
    done = done,
    on_background_error = on_background_error,
  })
end

local function link_request(executable, root, method, params, done)
  root = normalize_root(root)
  local request = { method = method, params = params, done = done }
  if active then
    if
      active.done
      or active.graph_done
      or active.link_request
      or (active.pending and active.pending ~= "workspace/watch")
    then
      done(nil, "backend already has a foreground request")
      return
    end
    if active.executable == executable and active.root == root then
      active.link_request = request
      if not active.pending then
        send_link_request(active)
      end
      return
    end
    if active.status then
      done(nil, "the live index is watching another workspace; use :IgneousRefresh to switch")
      return
    end
    M.stop()
  end
  start({
    executable = executable,
    start_dir = root,
    discover = false,
    pinned = true,
    link_request = request,
  })
end

--- Resolve a link without refreshing the backend's live index.
function M.follow_link(executable, root, params, done)
  link_request(executable, root, follow_method, params, done)
end

--- Find link completions without refreshing the backend's live index.
function M.complete_link(executable, root, params, done)
  link_request(executable, root, completion_method, params, done)
end

--- Find anchor completions without refreshing the backend's live index.
function M.complete_heading(executable, root, params, done)
  link_request(executable, root, heading_method, params, done)
end

function M.pick(executable, root, params, done)
  link_request(executable, root, picker_method, params, done)
end

--- Refresh and query the graph through the active workspace backend.
function M.graph(executable, root, query, done, on_background_error)
  M.refresh(executable, root, function(_, err)
    if err then
      done(nil, err)
      return
    end
    local state = active
    if not state or not state.supports_graph then
      done(nil, "backend does not support workspace graphs")
      return
    end
    if query.center and not state.supports_graph_center then
      done(nil, "backend does not support local graphs")
      return
    end
    state.graph_done = done
    close(state.poll)
    state.poll = nil
    local params = query
    if state.supports_graph_labels then
      state.graph_without_labels = query
      params = vim.tbl_extend("force", query, { include_labels = true })
    end
    send(state, "workspace/graph", params)
  end, on_background_error, "pinned")
end

-- Read the latest status without starting a process.
function M.status()
  return active and active.status and vim.deepcopy(active.status)
end

-- Register a portable relative path for polling; nil means no reply for it yet.
function M.contains(path)
  if not active or type(path) ~= "string" or path == "" or #path > 4096 then
    return nil
  end
  if not vim.tbl_contains(active.paths, path) then
    if #active.paths == path_limit then
      active.membership[table.remove(active.paths, 1)] = nil
    end
    active.paths[#active.paths + 1] = path
  end
  return active.membership[path]
end

function M.stop()
  for key, process in pairs(probes) do
    probes[key] = nil
    pcall(process.kill, process, 15)
  end
  local state = active
  if not state or not release(state) or state.exited then
    return
  end
  -- EOF lets the backend discard pending work and stop its watcher.
  if pcall(state.process.write, state.process, nil) then
    state.exit_deadline = vim.defer_fn(function()
      kill(state)
    end, 1000)
  else
    kill(state)
  end
end

return M
