local api = vim.api
local M = {}

local defaults = {
  enabled = true,
  filetypes = { "markdown" },
  backend = "igneous-backend",
  cli = "igneous",
  graph_colors = true,
}
local command = "IgneousToggle"
local command_description = "Toggle Igneous rendering in the current Markdown buffer"
local refresh_command = "IgneousRefresh"
local tags_command = "IgneousTags"
local graph_command = "IgneousGraph"
local local_graph_command = "IgneousLocalGraph"
local config, autocmds, presentation, backend, tags, graph_view, last_error, registered_commands
local attached = {}

local function record_error(err)
  last_error = tostring(err)
end

local function validate(opts)
  if opts ~= nil and type(opts) ~= "table" then
    error("igneous.setup: expected an options table", 3)
  end
  for key in pairs(opts or {}) do
    if type(key) ~= "string" then
      error("igneous.setup: option names must be strings", 3)
    end
  end

  local options = vim.tbl_extend("force", vim.deepcopy(defaults), vim.deepcopy(opts or {}))
  if type(options.enabled) ~= "boolean" then
    error("igneous.setup: enabled must be a boolean", 3)
  end
  if not vim.islist(options.filetypes) then
    error("igneous.setup: filetypes must be a list of nonempty strings", 3)
  end
  for _, filetype in ipairs(options.filetypes) do
    if type(filetype) ~= "string" or filetype == "" then
      error("igneous.setup: filetypes must be a list of nonempty strings", 3)
    end
  end
  if options.backend ~= false and (type(options.backend) ~= "string" or options.backend == "") then
    error("igneous.setup: backend must be an executable name or path, or false", 3)
  end
  if options.cli ~= false and (type(options.cli) ~= "string" or options.cli == "") then
    error("igneous.setup: cli must be an executable name or path, or false", 3)
  end
  if type(options.graph_colors) ~= "boolean" then
    error("igneous.setup: graph_colors must be a boolean", 3)
  end
  return options
end

local function eligible(buf)
  return config.enabled
    and api.nvim_buf_is_loaded(buf)
    and vim.bo[buf].buftype == ""
    and vim.tbl_contains(config.filetypes, vim.bo[buf].filetype)
end

local function detach(buf)
  if attached[buf] then
    attached[buf] = nil
    local ok, err = pcall(presentation.detach, buf)
    if not ok then
      record_error(err)
    end
  end
end

local function reconcile(buf)
  if not eligible(buf) then
    detach(buf)
  elseif not attached[buf] then
    local ok, err = pcall(function()
      presentation = presentation or require("igneous.presentation")
      presentation.attach(buf, record_error)
    end)
    if ok then
      attached[buf] = true
    else
      if presentation then
        pcall(presentation.detach, buf)
      end
      record_error(err)
    end
  end
end

local function toggle()
  local buf = api.nvim_get_current_buf()
  reconcile(buf)
  if not attached[buf] then
    local reason = eligible(buf) and "rendering is unavailable; see :checkhealth igneous"
      or "rendering is disabled for the current buffer"
    vim.notify("Igneous: " .. reason, vim.log.levels.WARN)
    return
  end

  local ok, err = pcall(presentation.toggle, buf)
  if not ok then
    detach(buf)
    record_error(err)
    vim.notify("Igneous: rendering could not be toggled; see :checkhealth igneous", vim.log.levels.WARN)
  end
end

local function report_backend_error(err)
  record_error(err)
  vim.notify("Igneous: " .. err, vim.log.levels.WARN)
end

local function refresh(request)
  if config.backend == false then
    vim.notify("Igneous: backend refresh is disabled", vim.log.levels.WARN)
    return
  end
  backend = backend or require("igneous.backend")
  local root = request.args == "" and vim.fn.getcwd() or vim.fn.fnamemodify(request.args, ":p")
  backend.refresh(config.backend, root, function(documents, err)
    if err then
      report_backend_error(err)
    else
      vim.notify(("Igneous: indexed %d documents"):format(documents))
    end
  end, report_backend_error)
end

local function edit_tags(request)
  local buf = api.nvim_get_current_buf()
  if config.cli == false or not eligible(buf) then
    vim.notify("Igneous: tag edits are disabled for this buffer", vim.log.levels.WARN)
    return
  end
  tags = tags or require("igneous.tags")
  tags.edit(buf, config.cli, request.args, function(changed, err)
    if err then
      record_error(err)
      vim.notify("Igneous: " .. err, vim.log.levels.WARN)
    elseif changed then
      vim.notify("Igneous: tags updated in the buffer")
    else
      vim.notify("Igneous: tags already match")
    end
  end)
end

local function note_center(root, name, done)
  -- Use on-disk spelling on filesystems that accept case variants. Neovim's
  -- minimum runtime annotations do not list this asynchronous libuv API.
  ---@diagnostic disable-next-line: undefined-field
  local realpath = vim.uv.fs_realpath
  realpath(root, function(_, directory)
    if not directory then
      vim.schedule(function()
        done(nil, "could not resolve the working-directory workspace")
      end)
      return
    end
    realpath(
      name,
      vim.schedule_wrap(function(_, file)
        if not file then
          done(nil, "could not resolve the current note")
          return
        end
        local opts = { expand_env = false }
        local path = vim.fs.normalize(file, opts)
        local prefix = vim.fs.normalize(directory, opts):gsub("/$", "") .. "/"
        if vim.startswith(path, prefix) then
          done(path:sub(#prefix + 1))
        else
          done(nil, "current note is outside the working-directory workspace")
        end
      end)
    )
  end)
end

local function show_graph(request, local_graph)
  if config.backend == false then
    report_backend_error("workspace graphs are disabled")
    return
  end
  graph_view = graph_view or require("igneous.graph")
  local mode, query = graph_view.options(request.args, local_graph and local_graph_command or graph_command)
  if not mode then
    report_backend_error(query)
    return
  end
  local win, buf = api.nvim_get_current_win(), api.nvim_get_current_buf()
  local root, options = vim.fn.getcwd(), config
  local name
  local function still_current()
    return config == options
      and api.nvim_get_current_win() == win
      and api.nvim_get_current_buf() == buf
      and (not name or api.nvim_buf_get_name(buf) == name)
  end
  local function request_graph(directory, center)
    query.center = center
    backend = backend or require("igneous.backend")
    backend.graph(options.backend, directory, query, function(graph, err)
      if not still_current() then
        return
      end
      if err then
        report_backend_error(err)
      else
        local _, open_error = graph_view.open(graph, mode, win, options.graph_colors, directory, center)
        if open_error then
          report_backend_error(open_error)
        end
      end
    end, report_backend_error)
  end

  if not local_graph then
    request_graph(root)
    return
  end
  local selected_root, selected_path = graph_view.selection(buf, api.nvim_win_get_cursor(win)[1])
  if selected_root then
    if selected_path then
      request_graph(selected_root, selected_path)
    else
      report_backend_error("place the cursor on a graph note or link")
    end
    return
  end
  name = api.nvim_buf_get_name(buf)
  if name == "" or vim.bo[buf].buftype ~= "" then
    report_backend_error("open an indexed note or select a graph note")
    return
  end
  note_center(root, name, function(center, err)
    if not still_current() then
      return
    end
    if center then
      request_graph(root, center)
    else
      report_backend_error(err)
    end
  end)
end

---@class IgneousOptions
---@field enabled? boolean
---@field filetypes? string[]
---@field backend? string|false
---@field cli? string|false
---@field graph_colors? boolean

--- Apply editor configuration, using defaults for omitted options.
---@param opts? IgneousOptions
function M.setup(opts)
  local options = validate(opts)
  if vim.fn.has("nvim-0.10") ~= 1 then
    error("igneous.setup: Neovim 0.10 or newer is required", 2)
  end

  if not config then
    local existing = api.nvim_get_commands({})
    for _, name in ipairs({ command, refresh_command, tags_command, graph_command, local_graph_command }) do
      if existing[name] then
        error("igneous.setup: :" .. name .. " is already defined", 2)
      end
    end
    api.nvim_create_user_command(command, toggle, { desc = command_description, force = false })
    api.nvim_create_user_command(refresh_command, refresh, {
      desc = "Refresh an Igneous workspace with the Rust backend",
      nargs = "?",
      complete = "dir",
      force = false,
    })
    api.nvim_create_user_command(tags_command, edit_tags, {
      desc = "Replace frontmatter tags with a JSON array of strings",
      nargs = "+",
      force = false,
    })
    local graph_opts = {
      desc = "Open the workspace graph in a read-only split",
      nargs = "*",
      complete = function(lead, command_line, cursor)
        if command_line:sub(1, cursor):match("^%s*%S+%s+%S+%s") then
          return {}
        end
        return vim.tbl_filter(function(mode)
          return vim.startswith(mode, lead)
        end, { "unicode", "ascii" })
      end,
      force = false,
    }
    api.nvim_create_user_command(graph_command, show_graph, graph_opts)
    graph_opts.desc = "Open the one-hop graph around the current or selected note"
    api.nvim_create_user_command(local_graph_command, function(request)
      show_graph(request, true)
    end, graph_opts)
    existing = api.nvim_get_commands({})
    registered_commands = {
      [command] = existing[command],
      [refresh_command] = existing[refresh_command],
      [tags_command] = existing[tags_command],
      [graph_command] = existing[graph_command],
      [local_graph_command] = existing[local_graph_command],
    }
    autocmds = {
      api.nvim_create_autocmd({ "FileType", "BufEnter", "BufWinEnter" }, {
        desc = "Check Igneous buffer eligibility",
        callback = function(event)
          reconcile(event.buf)
        end,
      }),
      api.nvim_create_autocmd("OptionSet", {
        desc = "Check Igneous buffer eligibility after buftype changes",
        pattern = "buftype",
        callback = function()
          reconcile(api.nvim_get_current_buf())
        end,
      }),
      -- BufWipeout also fires on rename, which must preserve presentation state.
      api.nvim_create_autocmd("BufUnload", {
        desc = "Detach Igneous presentation on buffer unload",
        callback = function(event)
          detach(event.buf)
        end,
      }),
      api.nvim_create_autocmd("VimLeavePre", {
        desc = "Stop the Igneous workspace backend",
        callback = function()
          if backend then
            backend.stop()
          end
          if tags then
            tags.stop(true)
          end
        end,
      }),
    }
  end

  if backend and config and config.backend ~= options.backend then
    backend.stop()
  end
  if tags and config then
    -- An asynchronous preview was authorized against the previous configuration.
    tags.stop()
  end
  config, last_error = options, nil
  for buf in pairs(attached) do
    reconcile(buf)
  end
  for _, win in ipairs(api.nvim_list_wins()) do
    reconcile(api.nvim_win_get_buf(win))
  end
end

--- Release Igneous lifecycle and presentation resources.
function M.teardown()
  if not config then
    return
  end

  for _, id in ipairs(autocmds) do
    pcall(api.nvim_del_autocmd, id)
  end
  if backend then
    backend.stop()
    backend = nil
  end
  if tags then
    tags.stop(true)
    tags = nil
  end
  local closing_graph = graph_view
  graph_view = nil
  local commands = api.nvim_get_commands({})
  for name, original in pairs(registered_commands) do
    local current = commands[name]
    if
      current
      and current.callback == original.callback
      and current.definition == original.definition
      and current.script_id == original.script_id
    then
      api.nvim_del_user_command(name)
    end
  end
  config, autocmds, last_error, registered_commands = nil, nil, nil, nil
  for buf in pairs(attached) do
    detach(buf)
  end
  if presentation then
    local ok, err = pcall(presentation.teardown)
    presentation = nil
    if not ok then
      record_error(err)
    end
  end
  -- Closing a split can run user hooks that call teardown again.
  if closing_graph then
    closing_graph.teardown()
  end
end

-- Called by the runtime plugin after explicit user configuration, if any.
function M._bootstrap()
  if not config and vim.fn.has("nvim-0.10") == 1 then
    local ok, err = pcall(M.setup)
    if not ok then
      record_error(err)
    end
  end
end

-- Read by :checkhealth without activating presentation.
function M._status()
  return config ~= nil, config and config.enabled, last_error
end

-- Read the active workspace index without starting a subprocess.
function M._workspace_contains(relative)
  if backend then
    return backend.contains(relative)
  end
end

return M
