--- Explicit, local PNG preview in a disposable float. Kitty's virtual
--- placement keeps the picture attached to cells through terminal redraws.
local api = vim.api
local M = {}
local active, job
local namespace = api.nvim_create_namespace("igneous.image")
local id = 0x800000 + (vim.fn.getpid() % 0x800000)

local function capable()
  local ui = api.nvim_list_uis()
  local terminal = vim.env.TMUX and vim.env.IGNEOUS_KITTY_TMUX == "1"
    or not vim.env.TMUX and vim.env.TERM == "xterm-kitty"
  return terminal
    and vim.o.termguicolors
    and #ui == 1
    and ui[1].stdout_tty
    and ui[1].rgb
    and type(rawget(api, "nvim_ui_send")) == "function"
end

local function send(state, body)
  local command = "\027_G" .. body .. "\027\\"
  if state.tmux then
    command = "\027Ptmux;" .. command:gsub("\027", "\027\027") .. "\027\\"
  end
  rawget(api, "nvim_ui_send")(command)
end

function M.stop()
  local state = active
  active = nil
  if job then
    pcall(job.kill, job, 15)
    job = nil
  end
  if not state then
    return
  end
  for _, event in ipairs(state.events) do
    pcall(api.nvim_del_autocmd, event)
  end
  if state.win and api.nvim_win_is_valid(state.win) and api.nvim_get_hl_ns({ winid = state.win }) == namespace then
    api.nvim_win_set_hl_ns(state.win, state.previous)
  end
  if state.sent then
    pcall(send, state, ("a=d,d=I,i=%d,q=2;"):format(id))
  end
  if state.buf and api.nvim_buf_is_valid(state.buf) then
    pcall(api.nvim_buf_delete, state.buf, {})
  end
end

-- Kitty row indices. Adjacent cells inherit the next column.
local marks = {
  0x305,
  0x30D,
  0x30E,
  0x310,
  0x312,
  0x33D,
  0x33E,
  0x33F,
  0x346,
  0x34A,
  0x34B,
  0x34C,
  0x350,
  0x351,
  0x352,
  0x357,
  0x35B,
  0x363,
  0x364,
  0x365,
  0x366,
  0x367,
  0x368,
  0x369,
}

local function display(state, data)
  local width, height = math.min(vim.o.columns - 6, 80), math.min(vim.o.lines - 6, #marks)
  if width < 4 or height < 2 then
    error("terminal too small")
  end
  local placeholder = vim.fn.nr2char(0x10EEEE)
  local rows = {}
  for i = 1, height do
    rows[i] = placeholder .. vim.fn.nr2char(marks[i]) .. placeholder:rep(width - 1)
  end
  local buf = api.nvim_create_buf(false, true)
  state.buf = buf
  api.nvim_set_option_value("bufhidden", "wipe", { buf = buf })
  api.nvim_buf_set_lines(buf, 0, -1, true, rows)
  api.nvim_set_option_value("modifiable", false, { buf = buf })
  local win = api.nvim_open_win(buf, true, {
    relative = "editor",
    style = "minimal",
    border = "single",
    width = width,
    height = height,
    col = math.floor((vim.o.columns - width - 2) / 2),
    row = math.floor((vim.o.lines - height - 2) / 2),
  })
  if state ~= active or not api.nvim_win_is_valid(win) or api.nvim_win_get_buf(win) ~= buf then
    return
  end
  api.nvim_set_hl(namespace, "Normal", { fg = id })
  api.nvim_set_hl(namespace, "NormalFloat", { fg = id })
  state.win, state.previous = win, api.nvim_get_hl_ns({ winid = win })
  api.nvim_win_set_hl_ns(win, namespace)
  state.events[1] = api.nvim_create_autocmd({ "VimResized", "VimLeavePre" }, { callback = M.stop })
  local function detach()
    if active == state then
      state.buf = nil
      M.stop()
    end
  end
  state.events[2] = api.nvim_create_autocmd("WinClosed", { pattern = tostring(win), callback = detach })
  state.events[3] = api.nvim_create_autocmd({ "BufWinLeave", "BufWipeout" }, { buffer = buf, callback = detach })
  state.sent = true
  local prefix = ("a=T,U=1,f=100,q=2,i=%d,c=%d,r=%d,"):format(id, width, height)
  for start = 1, #data, 4096 do
    local more = start + 4095 < #data and "1" or "0"
    send(state, prefix .. "m=" .. more .. ";" .. data:sub(start, start + 4095))
    prefix = ""
  end
end

function M.open(options, configured, source_workspace, report)
  M.stop()
  if not capable() then
    vim.notify("Igneous: image preview is text only in this terminal")
    return
  end
  local win, buf = api.nvim_get_current_win(), api.nvim_get_current_buf()
  local name, tick = api.nvim_buf_get_name(buf), api.nvim_buf_get_changedtick(buf)
  local row = api.nvim_win_get_cursor(win)[1]
  local bo = vim.bo[buf]
  if
    not options.backend
    or not options.cli
    or bo.modified
    or name == ""
    or bo.buftype ~= ""
    or not vim.tbl_contains(options.filetypes, bo.filetype)
  then
    report("image preview requires a saved Markdown note, backend and CLI")
    return
  end
  local state = { events = {}, tmux = vim.env.TMUX ~= nil }
  active = state
  local function current()
    return active == state
      and configured()
      and api.nvim_get_current_win() == win
      and api.nvim_get_current_buf() == buf
      and api.nvim_buf_get_name(buf) == name
      and api.nvim_buf_get_changedtick(buf) == tick
      and api.nvim_win_get_cursor(win)[1] == row
      and not bo.modified
  end
  source_workspace(options.backend, name, current, function(workspace, relative)
    local args = { options.cli, "--_editor-image-v1", workspace.path, relative, tostring(row) }
    job = require("igneous.cli_read")(args, 3 * 1024 * 1024, function(bytes)
      if not current() or not capable() then
        return
      end
      job = nil
      local ok, result = pcall(vim.json.decode, bytes or "")
      if
        not ok
        or type(result) ~= "table"
        or result.version ~= 1
        or type(result.png) ~= "string"
        or result.png == ""
        or result.png:find("[^A-Za-z0-9+/=]")
        or type(result.source) ~= "string"
        or not require("igneous.navigation").matches(buf, result.source)
      then
        report("local PNG unavailable on this line, or note changed")
        return
      end
      if not pcall(display, state, result.png) then
        M.stop()
        report("image preview unavailable")
      end
    end)
  end)
end

return M
