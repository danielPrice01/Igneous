local M = {}
local active
local limit = 1048576

local function send(state, method, params)
  local ok = pcall(state.process.write, state.process, vim.json.encode({
    jsonrpc = "2.0",
    id = state.id,
    method = method,
    params = params,
  }) .. "\n")
  return ok
end

local function release(state)
  if active ~= state then
    return false
  end
  active = nil
  if state.deadline and not state.deadline:is_closing() then
    state.deadline:close()
  end
  return true
end

local function finish(state, documents, err)
  if not release(state) then
    return
  end
  if err then
    pcall(state.process.kill, state.process, 9)
  end
  state.done(documents, err)
end

local function reply(state, frame)
  local ok, message = pcall(vim.json.decode, frame)
  if not ok or type(message) ~= "table" or message.jsonrpc ~= "2.0" or message.id ~= state.id then
    finish(state, nil, "backend sent an invalid reply")
    return
  end
  if type(message.error) == "table" and type(message.error.message) == "string" then
    finish(state, nil, vim.fn.strtrans(message.error.message))
    return
  end

  local result = message.result
  if state.id == 1 and type(result) == "table" and result.version == 1 then
    state.id = 2
    if not send(state, "workspace/refresh", vim.empty_dict()) then
      finish(state, nil, "could not send backend refresh")
    end
  elseif state.id == 2 and type(result) == "table" then
    local count = result.documents
    if type(count) ~= "number" or count < 0 or count % 1 ~= 0 then
      finish(state, nil, "backend sent an invalid document count")
      return
    end
    state.documents = count
    state.id = 3
    if not send(state, "shutdown", vim.empty_dict()) then
      finish(state, nil, "could not send backend shutdown")
    end
  elseif state.id == 3 and result == vim.NIL then
    state.id = 4
  else
    finish(state, nil, "backend sent an incompatible reply")
  end
end

local function drain(state)
  state.scheduled = false
  if state.read_error then
    finish(state, nil, state.read_error)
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

function M.refresh(executable, root, done)
  if active then
    done(nil, "backend refresh is already running")
    return
  end
  local state = { id = 1, buffer = "", done = done }
  active = state
  local ok, process = pcall(vim.system, { executable }, {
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
    vim.schedule(function()
      if active ~= state then
        return
      end
      drain(state)
      if result.code == 0 and state.id == 4 and state.buffer == "" then
        finish(state, state.documents)
      else
        finish(state, nil, "backend exited before completing the refresh")
      end
    end)
  end)
  if not ok then
    active = nil
    done(nil, "could not start backend executable")
    return
  end
  state.process = process
  state.deadline = vim.defer_fn(function()
    finish(state, nil, "backend refresh timed out")
  end, 10000)
  if not send(state, "initialize", { versions = { 1 }, root = root }) then
    finish(state, nil, "could not initialize backend")
  end
end

function M.stop()
  local state = active
  if state and release(state) then
    pcall(state.process.kill, state.process, 9)
  end
end

return M
