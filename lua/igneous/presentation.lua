local api = vim.api
local M = {}
local redraw_namespace = api.nvim_create_namespace("igneous.presentation")
local session

local function native_code(current, buf)
  -- Neovim's runtime syntax and matchit use this flag on both supported
  -- versions. Read it without touching the buffer parser or its highlighter.
  return current.options and current.options.render_code and vim.b[buf].ts_highlight == true or false
end

-- Conceal is a window-local switch for buffer decorations. Only restore
-- values we still own, leaving subsequent user and plugin changes alone.
local function restore(current, win)
  local saved = current.windows[win]
  current.windows[win] = nil
  if saved and api.nvim_win_is_valid(win) and api.nvim_win_get_buf(win) == saved.buf then
    local wo = vim.wo[win]
    if wo.conceallevel == saved.level then
      api.nvim_set_option_value("conceallevel", saved.original_level, { win = win, scope = "local" })
    end
    if wo.concealcursor == saved.cursor then
      api.nvim_set_option_value("concealcursor", saved.original_cursor, { win = win, scope = "local" })
    end
  end
end

local function reading_window(current, win, buf)
  if current.windows[win] and current.windows[win].buf == buf then
    return
  end
  local wo = vim.wo[win]
  local level, cursor = wo.conceallevel, wo.concealcursor
  local saved = {
    buf = buf,
    original_level = level,
    original_cursor = cursor,
    level = math.max(2, level),
    cursor = cursor:find("n") and cursor or cursor .. "n",
  }
  current.windows[win] = saved
  api.nvim_set_option_value("conceallevel", saved.level, { win = win, scope = "local" })
  api.nvim_set_option_value("concealcursor", saved.cursor, { win = win, scope = "local" })
end

local function clear(current, buf)
  for win, saved in pairs(current.windows) do
    if saved.buf == buf then
      restore(current, win)
    end
  end
  if current.painted[buf] == nil then
    return
  end
  current.painted[buf] = nil
  if api.nvim_buf_is_loaded(buf) then
    current.render.clear(buf)
  end
end

local function clear_all(current)
  for buf in pairs(current.painted) do
    clear(current, buf)
  end
end

local function refresh(current)
  if api.nvim_get_mode().mode ~= "n" then
    clear_all(current)
    return
  end

  local visible = {}
  for _, win in ipairs(api.nvim_tabpage_list_wins(0)) do
    visible[api.nvim_win_get_buf(win)] = true
  end
  for buf in pairs(current.painted) do
    if not visible[buf] then
      clear(current, buf)
    end
  end

  for buf in pairs(visible) do
    if current.attached[buf] and api.nvim_buf_is_loaded(buf) then
      local tick = api.nvim_buf_get_changedtick(buf)
      local native = native_code(current, buf)
      local painted = current.painted[buf]
      if not painted or painted.tick ~= tick or painted.native ~= native then
        current.painted[buf] = { tick = tick, native = native }
        local ok, reading = pcall(current.render.paint, buf, current.options)
        if ok then
          current.painted[buf].reading = reading
        else
          clear(current, buf)
          if current.on_error then
            current.on_error(reading)
          end
        end
      end
    end
  end
  for _, win in ipairs(api.nvim_tabpage_list_wins(0)) do
    local buf = api.nvim_win_get_buf(win)
    local painted = current.painted[buf]
    if painted and painted.reading then
      reading_window(current, win, buf)
    else
      restore(current, win)
    end
  end
end

local function queue_refresh(current)
  if current.pending then
    return
  end
  current.pending = true
  vim.schedule(function()
    if session == current then
      current.pending = false
      refresh(current)
    end
  end)
end

local function start(on_error, options)
  local current = {
    windows = {},
    attached = {},
    painted = {},
    pending = false,
    render = require("igneous.render"),
    on_error = on_error,
    options = options,
    autocmds = {},
  }

  local function watch(events, opts)
    opts.desc = "Update Igneous presentation"
    current.autocmds[#current.autocmds + 1] = api.nvim_create_autocmd(events, opts)
  end

  -- TextChanged does not cover API edits in an unfocused split, and native
  -- highlighter start/stop has no event. Drop stale marks before drawing.
  api.nvim_set_decoration_provider(redraw_namespace, {
    on_win = function(_, _, buf)
      local painted = current.painted[buf]
      if
        painted and (painted.tick ~= api.nvim_buf_get_changedtick(buf) or painted.native ~= native_code(current, buf))
      then
        clear(current, buf)
        queue_refresh(current)
      end
      return false
    end,
  })
  watch({ "BufLeave", "BufWinLeave", "TabLeave" }, {
    callback = function(event)
      for win, saved in pairs(current.windows) do
        if event.event == "TabLeave" or saved.buf == event.buf then
          restore(current, win)
        end
      end
      queue_refresh(current)
    end,
  })
  watch({ "WinLeave", "WinNew" }, {
    callback = function()
      -- A split inherits its parent's temporary window-local options.
      local parent = current.windows[api.nvim_get_current_win()]
      if parent then
        for _, win in ipairs(api.nvim_tabpage_list_wins(0)) do
          if not current.windows[win] and api.nvim_win_get_buf(win) == parent.buf then
            current.windows[win] = parent
          end
        end
      end
    end,
  })
  watch("WinClosed", {
    callback = function(event)
      current.windows[tonumber(event.match)] = nil
    end,
  })
  watch("ModeChanged", {
    callback = function()
      -- Mode is editor-wide and extmarks apply to every view of a buffer.
      -- Clear synchronously so non-Normal modes never reuse a painted view.
      if api.nvim_get_mode().mode == "n" then
        queue_refresh(current)
      else
        clear_all(current)
      end
    end,
  })
  watch({ "BufEnter", "BufWinEnter", "WinNew", "WinClosed", "TabEnter" }, {
    callback = function()
      queue_refresh(current)
    end,
  })
  watch({ "TextChanged", "FileChangedShellPost" }, {
    callback = function(event)
      if current.attached[event.buf] then
        queue_refresh(current)
      end
    end,
  })
  watch("OptionSet", {
    pattern = { "ambiwidth", "emoji" },
    callback = function()
      if current.options and current.options.render_tables then
        clear_all(current)
        queue_refresh(current)
      end
    end,
  })
  watch("BufUnload", {
    callback = function(event)
      clear(current, event.buf)
    end,
  })
  watch("BufWipeout", {
    callback = function(event)
      if current.attached[event.buf] ~= nil then
        -- BufWipeout can also be emitted for a rename; check after it completes.
        vim.schedule(function()
          if session == current and not api.nvim_buf_is_valid(event.buf) then
            M.detach(event.buf)
          end
        end)
      end
    end,
  })
  return current
end

local function resolve(buf)
  if buf == 0 then
    return api.nvim_get_current_buf()
  end
  return buf
end

---Track an eligible buffer. Repeated calls preserve its toggle state.
---@param buf integer Buffer handle (0 for the current buffer).
---@param on_error? fun(err: any) Handler for paint failures in a new session.
---@param options? IgneousRenderOptions Initial presentation options.
function M.attach(buf, on_error, options)
  buf = resolve(buf)
  if not api.nvim_buf_is_valid(buf) then
    return
  end
  session = session or start(on_error, options)
  if session.attached[buf] == nil then
    session.attached[buf] = true
    queue_refresh(session)
  end
end

---Repaint with new display options, retaining per-buffer toggle state.
---@param options IgneousRenderOptions
function M.configure(options)
  if session then
    session.options = options
    clear_all(session)
    queue_refresh(session)
  end
end

---Release all presentation state and owned marks, allowing later attachment.
function M.teardown()
  if not session then
    return
  end
  local current = session
  session = nil
  api.nvim_set_decoration_provider(redraw_namespace, {})
  for _, id in ipairs(current.autocmds) do
    pcall(api.nvim_del_autocmd, id)
  end
  clear_all(current)
end

---Stop tracking a buffer and discard its toggle state.
---@param buf integer Buffer handle (0 for the current buffer).
function M.detach(buf)
  buf = resolve(buf)
  if not session or session.attached[buf] == nil then
    return
  end
  session.attached[buf] = nil
  clear(session, buf)
  if next(session.attached) == nil then
    M.teardown()
  end
end

---Toggle the owned rendering in all views of an attached buffer.
---@param buf integer Buffer handle (0 for the current buffer).
---@return boolean? enabled Nil if the buffer is not attached.
function M.toggle(buf)
  buf = resolve(buf)
  if not session or session.attached[buf] == nil then
    return nil
  end
  local enabled = not session.attached[buf]
  session.attached[buf] = enabled
  if enabled then
    queue_refresh(session)
  else
    clear(session, buf)
  end
  return enabled
end

return M
