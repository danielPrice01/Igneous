local api = vim.api
local M = {}

local defaults = {
  enabled = true,
  filetypes = { "markdown" },
  reading_view = true,
  render_math = false,
  render_tables = false,
  render_code = false,
  backend = "igneous-backend",
  cli = "igneous",
  graph_colors = true,
  graph_open_on_enter = false,
}
local command = "IgneousToggle"
local command_description = "Toggle Igneous rendering in the current Markdown buffer"
local refresh_command = "IgneousRefresh"
local bulk_tags_command = "IgneousBulkTags"
local tags_command = "IgneousTags"
local graph_command = "IgneousGraph"
local local_graph_command = "IgneousLocalGraph"
local graph_open_command = "IgneousGraphOpen"
local follow_command = "IgneousFollowLink"
local complete_command = "IgneousCompleteLink"
local mermaid_command = "IgneousMermaid"
local image_command = "IgneousImage"
local pdf_command = "IgneousOpenPDF"
local pick_command = "IgneousPick"
local checkbox_command = "IgneousToggleCheckbox"
local toc_command = "IgneousTOC"
local library_command = "IgneousLibrary"
local config, autocmds, presentation, backend, tags, graph_view, last_error, registered_commands
local library, library_token
local history = {}
local function remember(buf)
  if not config or not config.enabled or config.cli == false or vim.bo[buf].buftype ~= "" then
    return
  end
  local name = api.nvim_buf_get_name(buf)
  if not name:lower():match("%.md$") then
    return
  end
  name = vim.fs.normalize(name, { expand_env = false })
  for i, path in ipairs(history) do
    if path == name then
      table.remove(history, i)
      break
    end
  end
  table.insert(history, 1, name)
  history[129] = nil
end
local attached = {}
local insert_session = 0
local toc_request = 0

local function record_error(err)
  last_error = tostring(err)
end

local function valid_picker_sort(sort)
  return type(sort) == "table"
    and type(sort.key) == "string"
    and #sort.key <= 4096
    and not sort.key:find("\0", 1, true)
    and (sort.descending == nil or type(sort.descending) == "boolean")
    and vim.tbl_count(sort) == (sort.descending == nil and 1 or 2)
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
  for _, key in ipairs({ "reading_view", "render_math", "render_tables", "render_code" }) do
    if type(options[key]) ~= "boolean" then
      error("igneous.setup: " .. key .. " must be a boolean", 3)
    end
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
  if type(options.graph_open_on_enter) ~= "boolean" then
    error("igneous.setup: graph_open_on_enter must be a boolean", 3)
  end
  if options.picker_sort ~= nil and not valid_picker_sort(options.picker_sort) then
    error("igneous.setup: picker_sort needs a key string and optional descending boolean", 3)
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
      presentation.attach(buf, record_error, config)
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

local function toggle_checkbox()
  local buf = api.nvim_get_current_buf()
  if not eligible(buf) then
    vim.notify("Igneous: checkbox toggling is disabled for this buffer", vim.log.levels.WARN)
    return
  end
  require("igneous.editor_actions").toggle_checkbox(buf, api.nvim_win_get_cursor(0)[1] - 1)
end

local function open_toc()
  toc_request = toc_request + 1
  local buf, win = api.nvim_get_current_buf(), api.nvim_get_current_win()
  if not eligible(buf) then
    vim.notify("Igneous: heading navigation is disabled for this buffer", vim.log.levels.WARN)
    return
  end
  local request, options = toc_request, config
  local tick, filetype = api.nvim_buf_get_changedtick(buf), vim.bo[buf].filetype
  require("igneous.editor_actions").toc(buf, win, function()
    return toc_request == request
      and config == options
      and api.nvim_get_current_win() == win
      and api.nvim_get_current_buf() == buf
      and eligible(buf)
      and vim.bo[buf].filetype == filetype
      and api.nvim_buf_get_changedtick(buf) == tick
  end)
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
  root = vim.fs.normalize(root, { expand_env = false })
  backend.refresh(config.backend, root, function(documents, err)
    if err then
      report_backend_error(err)
    else
      vim.notify(("Igneous: indexed %d documents"):format(documents))
    end
  end, report_backend_error, request.args == "" and "discover" or nil)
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

-- The pinned runtime annotations omit this asynchronous libuv API.
---@diagnostic disable-next-line: undefined-field
local realpath = vim.uv.fs_realpath
local function graph_lstat(path, callback)
  ---@diagnostic disable-next-line: undefined-field
  return vim.uv.fs_lstat(path, callback)
end

local function pin_graph_workspace(root, done, canonical)
  realpath(
    root,
    vim.schedule_wrap(function(_, directory)
      if not directory then
        done(nil, "could not open the selected workspace")
        return
      end
      directory = vim.fs.normalize(directory, { expand_env = false })
      if canonical and directory ~= root then
        done(nil, "the workspace changed after discovery")
        return
      end
      graph_lstat(
        directory,
        vim.schedule_wrap(function(_, stat)
          done(stat and stat.type == "directory" and { path = directory, stat = stat } or nil)
        end)
      )
    end)
  )
end

local function same_graph_entry(saved, current)
  return current and saved.type == current.type and saved.dev == current.dev and saved.ino == current.ino
end

local function resolve_graph_path(root, name, done)
  realpath(
    name,
    vim.schedule_wrap(function(_, file)
      if not file then
        done(nil, "could not resolve the note")
        return
      end
      local opts = { expand_env = false }
      local path = vim.fs.normalize(file, opts)
      local prefix = vim.fs.normalize(root, opts):gsub("/$", "") .. "/"
      if vim.startswith(path, prefix) then
        done(path:sub(#prefix + 1), nil, path)
      else
        done(nil, "current note is outside the selected workspace")
      end
    end)
  )
end

local function with_workspace_note(workspace, path, still_selected, open_note)
  for _, part in ipairs(vim.split(path, "/", { plain = true })) do
    if part == "" or part == "." or part == ".." or part:find("\0", 1, true) then
      report_backend_error("invalid workspace note path")
      return
    end
  end
  if vim.fn.has("win32") == 1 and path:find("[:\\]") then
    report_backend_error("invalid workspace note path")
    return
  end
  local root = workspace.path
  resolve_graph_path(root, vim.fs.joinpath(root, path), function(relative, _, filename)
    if not still_selected() then
      return
    end
    if relative ~= path or not filename then
      report_backend_error("could not resolve the selected note in its workspace")
      return
    end
    graph_lstat(
      filename,
      vim.schedule_wrap(function(_, stat)
        if not still_selected() then
          return
        end
        if not stat or stat.type ~= "file" then
          report_backend_error("the selected note is no longer a regular file")
          return
        end
        -- Native opening uses a path. Recheck both identities immediately
        -- before opening and again if loading a buffer runs editor hooks.
        local function unchanged()
          if not same_graph_entry(workspace.stat, graph_lstat(root)) then
            report_backend_error("the workspace was replaced during navigation")
            return false
          end
          local same = same_graph_entry(stat, graph_lstat(filename))
          local canonical = same and realpath(filename)
          if not canonical or vim.fs.normalize(canonical, { expand_env = false }) ~= filename then
            report_backend_error("the selected note changed during navigation")
            return false
          end
          return true
        end
        if unchanged() then
          open_note(filename, unchanged, stat)
        end
      end)
    )
  end)
end

local function split_note(filename, layout)
  local split = ({ vertical = "vsplit", tab = "tabedit" })[layout] or "split"
  local opened = pcall(api.nvim_cmd, {
    cmd = split,
    mods = split ~= "tabedit" and { split = "belowright" } or nil,
    args = { filename },
    magic = { file = false, bar = false },
  }, {})
  if not opened then
    report_backend_error("could not open the selected note")
  end
  return opened
end

local function open_graph_note()
  local win, buf = api.nvim_get_current_win(), api.nvim_get_current_buf()
  local row, options = api.nvim_win_get_cursor(win)[1], config
  local workspace, path
  if graph_view then
    workspace, path = graph_view.selection(buf, row)
  end
  if not workspace or not path then
    report_backend_error("place the cursor on a graph note or link")
    return
  end
  local function still_selected()
    return options == config
      and api.nvim_get_current_win() == win
      and api.nvim_get_current_buf() == buf
      and api.nvim_win_get_cursor(win)[1] == row
  end
  with_workspace_note(workspace, path, still_selected, function(filename)
    split_note(filename)
  end)
end

local resolve_workspace, source_workspace
local latest_pick

--- Open a workspace picker. An optional presenter can use the same rows and
--- selection handling as the default vim.ui.select.
function M.pick(kind, query, present, sort, preview)
  local picker = require("igneous.picker")
  if preview and require("igneous.preview").active() then
    report_backend_error("return to the source window before starting another preview")
    return
  end
  if preview and kind ~= "documents" and kind ~= "grep" then
    report_backend_error("use :IgneousPick! documents [QUERY] or grep [TEXT]")
    return
  end
  if not picker.titles[kind] or (query and kind ~= "documents" and kind ~= "grep") then
    report_backend_error("use :IgneousPick documents [QUERY], grep [TEXT], labels, backlinks, or related")
    return
  end
  local options = config
  if not options or options.backend == false then
    report_backend_error("workspace pickers are disabled")
    return
  end
  if sort == nil then
    sort = options.picker_sort
  elseif not valid_picker_sort(sort) then
    report_backend_error("picker sort needs a key string and optional descending boolean")
    return
  end
  local token = {}
  latest_pick = token
  present = present or vim.ui.select
  local win, buf = api.nvim_get_current_win(), api.nvim_get_current_buf()
  local name = api.nvim_buf_get_name(buf)
  local cursor = api.nvim_win_get_cursor(win)
  local tick = api.nvim_buf_get_changedtick(buf)
  local function current()
    return config == options
      and api.nvim_get_current_win() == win
      and api.nvim_get_current_buf() == buf
      and api.nvim_buf_get_name(buf) == name
      and (
        not preview
        or (
          token == latest_pick
          and api.nvim_buf_get_changedtick(buf) == tick
          and vim.deep_equal(cursor, api.nvim_win_get_cursor(win))
        )
      )
  end
  local function request(workspace, params)
    if not current() then
      return
    end
    backend.pick(options.backend, workspace.path, params, function(result, err)
      if not current() then
        return
      end
      if err then
        report_backend_error(err)
        return
      end
      local items = picker.rows(params.kind, result)
      if not items then
        report_backend_error("backend sent invalid picker results")
        return
      elseif #items == 0 then
        vim.notify("Igneous: no matching picker results")
        return
      end
      local prompt = picker.titles[params.kind] .. (result.truncated and " (first 128)" or "")
      local chosen = false
      present(
        items,
        { prompt = prompt, format_item = picker.format, metadata_order = params.sort ~= nil },
        function(item, _, layout)
          if chosen or not current() or not item or not vim.tbl_contains(items, item) then
            return
          end
          chosen = true
          if item.tag then
            request(workspace, { kind = "documents", tag = item.tag, sort = sort })
            return
          end
          with_workspace_note(workspace, item.path, current, function(filename, unchanged, stat)
            if preview then
              require("igneous.preview").show(filename, stat, item, current, unchanged, report_backend_error)
              return
            end
            if split_note(filename, layout) and item.line and config == options and unchanged() then
              local opened = api.nvim_get_current_buf()
              if
                require("igneous.file").buffer_has_path(opened, filename)
                and item.line <= api.nvim_buf_line_count(opened)
                and api.nvim_buf_get_lines(opened, item.line - 1, item.line, true)[1] == item.text
              then
                api.nvim_win_set_cursor(0, { item.line, 0 })
              else
                report_backend_error("the matching line changed after search")
              end
            end
          end)
        end
      )
    end)
  end
  local function run(text)
    if not current() or (kind == "grep" and (not text or text == "")) then
      return
    end
    if kind == "backlinks" or kind == "related" then
      if name == "" or vim.bo[buf].buftype ~= "" then
        report_backend_error("open a workspace note first")
        return
      end
      source_workspace(options.backend, name, current, function(workspace, source)
        request(workspace, { kind = kind, source = source })
      end)
    else
      resolve_workspace(options.backend, vim.fn.getcwd(), current, function(root, canonical)
        pin_graph_workspace(root, function(workspace, err)
          if not current() then
            return
          elseif not workspace then
            report_backend_error(err or "could not open the selected workspace")
            return
          end
          request(workspace, { kind = kind, query = text, sort = kind == "documents" and sort or nil })
        end, canonical)
      end)
    end
  end
  if kind == "grep" and not query then
    vim.ui.input({ prompt = "Igneous grep literal: " }, run)
  else
    run(query)
  end
end

local function browse(request)
  local options = config
  if not options or not options.cli or not options.backend then
    return report_backend_error("library disabled")
  end
  local win, buf = api.nvim_get_current_win(), api.nvim_get_current_buf()
  local name = api.nvim_buf_get_name(buf)
  local cwd = vim.fn.getcwd()
  library = library or require("igneous.library")
  library.stop()
  library_token = request
  local function current()
    return library_token == request
      and config == options
      and api.nvim_get_current_win() == win
      and api.nvim_get_current_buf() == buf
      and api.nvim_buf_get_name(buf) == name
      and vim.fn.getcwd() == cwd
  end
  local function run(workspace, path)
    if not current() then
      return
    end
    if not workspace then
      return report_backend_error("library workspace unavailable")
    end
    library.run({
      root = workspace.path,
      cli = options.cli,
      history = history,
      path = path,
      current = current,
      fail = report_backend_error,
      open = function(relative)
        with_workspace_note(workspace, relative, current, function(filename)
          split_note(filename)
        end)
      end,
    }, request.fargs)
  end
  if request.fargs[1] == "add" or request.fargs[1] == "remove" then
    if name == "" then
      return report_backend_error("open an indexed note first")
    end
    source_workspace(options.backend, name, current, run)
  else
    resolve_workspace(options.backend, cwd, current, function(root, canonical)
      pin_graph_workspace(root, function(workspace)
        run(workspace)
      end, canonical)
    end)
  end
end

function resolve_workspace(executable, start, current, done)
  backend = backend or require("igneous.backend")
  backend.resolve_workspace(executable, start, function(root, err, canonical)
    if not current() then
      return
    end
    if not root then
      report_backend_error(err or "could not resolve the workspace")
      return
    end
    done(root, canonical)
  end)
end

function source_workspace(executable, name, current, done)
  resolve_workspace(executable, vim.fn.getcwd(), current, function(root, canonical)
    pin_graph_workspace(root, function(workspace, pin_error)
      if not current() then
        return
      end
      if not workspace then
        report_backend_error(pin_error or "could not open the selected workspace")
        return
      end
      resolve_graph_path(workspace.path, name, function(relative, err, source)
        if not current() then
          return
        end
        if relative then
          done(workspace, relative, source)
        else
          report_backend_error(err)
        end
      end)
    end, canonical)
  end)
end

local function follow_link()
  local options = config
  local win, buf = api.nvim_get_current_win(), api.nvim_get_current_buf()
  local name = api.nvim_buf_get_name(buf)
  if options.backend == false then
    report_backend_error("following links is disabled")
    return
  end
  if name == "" or vim.bo[buf].buftype ~= "" or not vim.tbl_contains(options.filetypes, vim.bo[buf].filetype) then
    report_backend_error("open a saved Markdown note to follow a link")
    return
  end
  if vim.bo[buf].modified then
    report_backend_error("save the source buffer before following a link")
    return
  end
  local cursor, tick = api.nvim_win_get_cursor(win), api.nvim_buf_get_changedtick(buf)
  local function still_selected()
    return options == config
      and api.nvim_get_current_win() == win
      and api.nvim_get_current_buf() == buf
      and api.nvim_buf_get_name(buf) == name
      and api.nvim_buf_get_changedtick(buf) == tick
      and not vim.bo[buf].modified
      and vim.deep_equal(api.nvim_win_get_cursor(win), cursor)
  end
  source_workspace(options.backend, name, still_selected, function(workspace, relative, source)
    backend = backend or require("igneous.backend")
    local query = { source = relative, line = cursor[1], column = cursor[2] }
    backend.follow_link(options.backend, workspace.path, query, function(result, err)
      if not still_selected() then
        return
      end
      if err then
        report_backend_error(err)
        return
      end
      local navigation = require("igneous.navigation")
      local target, result_error = navigation.target(result, relative, buf)
      if not target then
        report_backend_error(result_error or "backend sent no link target")
        return
      end
      with_workspace_note(workspace, target.path, still_selected, function(filename, unchanged)
        navigation.open(win, filename, target, {
          source = source,
          still_selected = still_selected,
          configured = function()
            return options == config
          end,
          unchanged = unchanged,
          report_error = report_backend_error,
        })
      end)
    end)
  end)
end

local function complete_link()
  local options = config
  local function available()
    return api.nvim_get_mode().mode == "i" and vim.fn.complete_info({ "mode" }).mode == ""
  end
  if not available() then
    return
  end
  local win, buf = api.nvim_get_current_win(), api.nvim_get_current_buf()
  local name = api.nvim_buf_get_name(buf)
  if name == "" or vim.bo[buf].buftype ~= "" or not vim.tbl_contains(options.filetypes, vim.bo[buf].filetype) then
    return
  end
  local completion = require("igneous.completion")
  local session = insert_session
  local cursor, tick = api.nvim_win_get_cursor(win), api.nvim_buf_get_changedtick(buf)
  local context = completion.context(api.nvim_get_current_line(), cursor[2])
  if not context then
    return
  end
  if options.backend == false then
    report_backend_error("link completion is disabled")
    return
  end
  if not completion.in_markdown(buf, cursor[1] - 1, context.opening) then
    return
  end
  local function current()
    return options == config
      and insert_session == session
      and available()
      and api.nvim_get_current_win() == win
      and api.nvim_get_current_buf() == buf
      and api.nvim_buf_get_name(buf) == name
      and api.nvim_buf_get_changedtick(buf) == tick
      and vim.deep_equal(api.nvim_win_get_cursor(win), cursor)
  end
  source_workspace(options.backend, name, current, function(workspace, relative)
    backend = backend or require("igneous.backend")
    local request = backend.complete_link
    local query = { source = relative, query = context.query }
    if context.target then
      request = backend.complete_heading
      query.target, query.wiki = context.target, context.wiki
    end
    request(options.backend, workspace.path, query, function(result, err)
      if not current() then
        return
      end
      if err then
        report_backend_error(err)
        return
      end
      local items = completion.items(result, context.target ~= nil)
      if not items then
        report_backend_error("backend sent invalid link completions")
      elseif #items > 0 and not pcall(vim.fn.complete, context.start, items) then
        report_backend_error("could not show link completions")
      end
    end)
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
  local function request_graph(workspace, center)
    query.center = center
    backend = backend or require("igneous.backend")
    backend.graph(options.backend, workspace.path, query, function(graph, err)
      if not still_current() then
        return
      end
      if err then
        report_backend_error(err)
      else
        local graph_buf, open_error = graph_view.open(graph, mode, win, options.graph_colors, workspace, center)
        if open_error then
          report_backend_error(open_error)
        elseif graph_buf and options.graph_open_on_enter then
          api.nvim_buf_call(graph_buf, function()
            if vim.fn.maparg("<CR>", "n") == "" then
              vim.keymap.set("n", "<CR>", open_graph_note, {
                buffer = graph_buf,
                desc = "Open the selected graph note",
                silent = true,
              })
            end
          end)
        end
      end
    end, report_backend_error)
  end

  local selected_workspace, selected_path
  if local_graph then
    selected_workspace, selected_path = graph_view.selection(buf, api.nvim_win_get_cursor(win)[1])
    if selected_workspace and not selected_path then
      report_backend_error("place the cursor on a graph note or link")
      return
    end
    if not selected_workspace then
      name = api.nvim_buf_get_name(buf)
      if name == "" or vim.bo[buf].buftype ~= "" then
        report_backend_error("open an indexed note or select a graph note")
        return
      end
    end
  end
  local function open_workspace(directory, canonical)
    pin_graph_workspace(directory, function(workspace, pin_error)
      if not still_current() then
        return
      end
      if not workspace then
        report_backend_error(pin_error or "could not open the selected workspace")
        return
      end
      if selected_workspace and not same_graph_entry(selected_workspace.stat, workspace.stat) then
        report_backend_error("the graph workspace was replaced; refresh the graph")
        return
      end
      if not name then
        request_graph(workspace, selected_path)
        return
      end
      resolve_graph_path(workspace.path, name, function(center, err)
        if not still_current() then
          return
        end
        if center then
          request_graph(workspace, center)
        else
          report_backend_error(err)
        end
      end)
    end, canonical)
  end
  if selected_workspace then
    open_workspace(selected_workspace.path, true)
  else
    resolve_workspace(options.backend, root, still_current, open_workspace)
  end
end

---@class IgneousOptions: IgneousRenderOptions
---@field enabled? boolean
---@field filetypes? string[]
---@field backend? string|false
---@field cli? string|false
---@field graph_colors? boolean
---@field graph_open_on_enter? boolean
---@field picker_sort? { key: string, descending: boolean? }

--- Apply editor configuration, using defaults for omitted options.
---@param opts? IgneousOptions
function M.setup(opts)
  local options = validate(opts)
  if vim.fn.has("nvim-0.10") ~= 1 then
    error("igneous.setup: Neovim 0.10 or newer is required", 2)
  end

  if not config then
    local existing = api.nvim_get_commands({})
    for _, name in ipairs({
      command,
      refresh_command,
      tags_command,
      bulk_tags_command,
      graph_command,
      local_graph_command,
      graph_open_command,
      follow_command,
      complete_command,
      mermaid_command,
      image_command,
      pdf_command,
      library_command,
      pick_command,
      checkbox_command,
      toc_command,
    }) do
      if existing[name] then
        error("igneous.setup: :" .. name .. " is already defined", 2)
      end
    end
    api.nvim_create_user_command(command, toggle, { desc = command_description, force = false })
    api.nvim_create_user_command(checkbox_command, toggle_checkbox, {
      desc = "Toggle the Markdown checkbox on the current line",
      force = false,
    })
    api.nvim_create_user_command(toc_command, open_toc, {
      desc = "Select a Markdown heading in the current buffer",
      force = false,
    })
    api.nvim_create_user_command(refresh_command, refresh, {
      desc = "Refresh an Igneous workspace with the Rust backend",
      nargs = "?",
      complete = "dir",
      force = false,
    })
    api.nvim_create_user_command(bulk_tags_command, function(request)
      if not config.enabled or config.cli == false then
        vim.notify("Igneous: tag edits are disabled", vim.log.levels.WARN)
        return
      end
      tags = tags or require("igneous.tags")
      tags.bulk(request.args, config.cli, eligible)
    end, { desc = "Preview tag replacement in selected buffers", nargs = "+", force = false })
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
    api.nvim_create_user_command(graph_open_command, open_graph_note, {
      desc = "Open the selected graph note in a split",
      force = false,
    })
    api.nvim_create_user_command(follow_command, follow_link, {
      desc = "Follow the Markdown link under the cursor",
      force = false,
    })
    api.nvim_create_user_command(complete_command, complete_link, {
      desc = "Complete the Markdown link destination in Insert mode",
      force = false,
    })
    api.nvim_create_user_command(
      library_command,
      browse,
      { nargs = "+", force = false, desc = "Browse recent notes, bookmarks and saved filters" }
    )
    api.nvim_create_user_command(mermaid_command, function()
      if not eligible(api.nvim_get_current_buf()) then
        vim.notify("Igneous: enable Igneous in a Markdown buffer to preview a diagram")
        return
      end
      local active_config = config
      require("igneous.mermaid").open(function()
        return config == active_config
      end)
    end, { desc = "Preview a simple Mermaid flowchart as text", force = false })
    api.nvim_create_user_command(image_command, function()
      local active_config = config
      require("igneous.image").open(active_config, function()
        return active_config == config
      end, source_workspace, report_backend_error)
    end, { desc = "Preview a local Markdown image on the cursor line", force = false })
    api.nvim_create_user_command(pdf_command, function()
      local active_config = config
      require("igneous.pdf").open(active_config, function()
        return active_config == config
      end, source_workspace, with_workspace_note, report_backend_error)
    end, { desc = "Open the saved note's local PDF", force = false })
    api.nvim_create_user_command(pick_command, function(request)
      local kind, query = request.args:match("^%s*(%S+)%s*(.*)$")
      M.pick(kind, query ~= "" and query or nil, nil, nil, request.bang)
    end, {
      bang = true,
      nargs = "+",
      desc = "Pick workspace documents, grep results, labels, backlinks, or related notes",
      force = false,
    })
    existing = api.nvim_get_commands({})
    registered_commands = {
      [command] = existing[command],
      [refresh_command] = existing[refresh_command],
      [tags_command] = existing[tags_command],
      [bulk_tags_command] = existing[bulk_tags_command],
      [graph_command] = existing[graph_command],
      [local_graph_command] = existing[local_graph_command],
      [graph_open_command] = existing[graph_open_command],
      [follow_command] = existing[follow_command],
      [complete_command] = existing[complete_command],
      [mermaid_command] = existing[mermaid_command],
      [image_command] = existing[image_command],
      [pdf_command] = existing[pdf_command],
      [library_command] = existing[library_command],
      [pick_command] = existing[pick_command],
      [checkbox_command] = existing[checkbox_command],
      [toc_command] = existing[toc_command],
    }
    autocmds = {
      api.nvim_create_autocmd({ "FileType", "BufEnter", "BufWinEnter" }, {
        desc = "Check Igneous buffer eligibility",
        callback = function(event)
          if event.event == "BufEnter" then
            remember(event.buf)
          end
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
      api.nvim_create_autocmd({ "InsertEnter", "InsertLeave" }, {
        desc = "Invalidate pending Igneous link completion",
        callback = function()
          insert_session = insert_session + 1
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
          if library then
            library.stop()
          end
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

  if library then
    library.stop()
  end
  if backend and config and config.backend ~= options.backend then
    backend.stop()
  end
  if tags and config then
    -- An asynchronous preview was authorized against the previous configuration.
    tags.stop()
  end
  local previous = config
  config, last_error = options, nil
  remember(api.nvim_get_current_buf())
  if
    presentation
    and previous
    and (
      previous.reading_view ~= options.reading_view
      or previous.render_math ~= options.render_math
      or previous.render_tables ~= options.render_tables
      or previous.render_code ~= options.render_code
    )
  then
    presentation.configure(options)
  end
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

  history = {}
  if library then
    library.stop()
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
  if package.loaded["igneous.image"] then
    require("igneous.image").stop()
  end
  if package.loaded["igneous.pdf"] then
    require("igneous.pdf").stop()
  end
  if package.loaded["igneous.preview"] then
    require("igneous.preview").close()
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

---Window-local Markdown heading fold expression; opt in with 'foldexpr'.
---@return string|integer
function M.foldexpr()
  return require("igneous.heading_folds").foldexpr()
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
