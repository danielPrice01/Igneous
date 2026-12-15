local api = vim.api
-- Neovim 0.10's LuaLS definitions omit the luv filesystem API.
---@type table
local uv = vim.uv
local M = {}
local pending = {}
local guards = {}
local header_limit = 64 * 1024
local file_limit = 8 * 1024 * 1024
local request_limit = 1024 * 1024

local function buffer_options(buf)
  local bo = vim.bo[buf]
  return {
    buftype = bo.buftype,
    filetype = bo.filetype,
    modifiable = bo.modifiable,
    readonly = bo.readonly,
    binary = bo.binary,
    undolevels = bo.undolevels == -123456 and vim.go.undolevels or bo.undolevels,
    encoding = bo.fileencoding,
    format = bo.fileformat,
    bom = bo.bomb,
    eol = bo.endofline,
    fixeol = bo.fixendofline,
  }
end

local function original(state)
  local buf = state.buf
  return api.nvim_buf_is_loaded(buf)
    and api.nvim_buf_get_name(buf) == state.name
    and api.nvim_buf_get_changedtick(buf) == state.tick
    and not vim.bo[buf].modified
    and vim.deep_equal(buffer_options(buf), state.options)
end

local function same_file(first, current)
  return current
    and current.type == "file"
    and current.dev == first.dev
    and current.ino == first.ino
    and current.size == first.size
    and current.mtime.sec == first.mtime.sec
    and current.mtime.nsec == first.mtime.nsec
    and current.ctime.sec == first.ctime.sec
    and current.ctime.nsec == first.ctime.nsec
end

local function read_flags()
  local constants = uv.constants
  if constants.O_NONBLOCK then
    return constants.O_RDONLY + constants.O_NONBLOCK + (constants.O_NOFOLLOW or 0)
  end
  return "r"
end

local function read_file(name, size, done)
  -- Nonblocking on Unix in case a regular file is replaced by a pipe.
  uv.fs_open(name, read_flags(), 0, function(open_error, fd)
    if open_error or not fd then
      done(nil)
      return
    end
    uv.fs_read(fd, size + 1, 0, function(read_error, bytes)
      uv.fs_close(fd, function(close_error)
        done(not read_error and not close_error and bytes or nil)
      end)
    end)
  end)
end

local function clear_guard(buf)
  local ids = guards[buf]
  if ids then
    guards[buf] = nil
    for _, id in ipairs(ids) do
      pcall(api.nvim_del_autocmd, id)
    end
  end
end

local function protect_write(buf, name, stat, original_bytes)
  clear_guard(buf)
  local function normalized_path(path)
    local absolute = vim.fn.fnamemodify(path, ":p")
    local parent = vim.fn.resolve(vim.fs.dirname(absolute))
    local normalized = vim.fs.normalize(vim.fs.joinpath(parent, vim.fs.basename(absolute)))
    return vim.fn.has("win32") == 1 and normalized:lower() or normalized
  end
  local canonical = normalized_path(name)
  local function original_path(event)
    return normalized_path(event.match) == canonical
  end
  local function verify_disk()
    if not same_file(stat, uv.fs_lstat(name)) then
      return false
    end
    local fd = uv.fs_open(name, read_flags(), 0)
    if not fd then
      return false
    end
    local bytes = same_file(stat, uv.fs_fstat(fd)) and uv.fs_read(fd, stat.size + 1, 0)
    return uv.fs_close(fd) and bytes == original_bytes and same_file(stat, uv.fs_lstat(name))
  end
  guards[buf] = {
    api.nvim_create_autocmd({ "BufWritePre", "FileWritePre" }, {
      buffer = buf,
      desc = "Refuse writing an Igneous tag edit over a changed note",
      callback = function(event)
        if original_path(event) and not verify_disk() then
          error("Igneous: note changed on disk; reload it before saving tags", 0)
        end
      end,
    }),
    api.nvim_create_autocmd({ "BufWritePost", "FileWritePost" }, {
      buffer = buf,
      desc = "Release the Igneous tag edit guard after saving",
      callback = function(event)
        if original_path(event) then
          clear_guard(buf)
        end
      end,
    }),
    api.nvim_create_autocmd({ "BufReadPost", "BufWipeout" }, {
      buffer = buf,
      desc = "Release the Igneous tag edit guard after reload or wipeout",
      callback = function()
        clear_guard(buf)
      end,
    }),
  }
end

local function header_prefix(lines, newline, eol)
  if lines[1] ~= "---" then
    -- Give the helper the line ending for a new header, without copying body text.
    return newline
  end
  local length = 0
  for row = 2, #lines do
    if lines[row] == "---" then
      local last_newline = (row < #lines or eol) and newline or ""
      return table.concat(lines, newline, 1, row) .. last_newline
    end
    length = length + #lines[row] + #newline
    if length > header_limit then
      return nil, "frontmatter exceeds 64 KiB"
    end
  end
  return nil, "frontmatter is missing its closing fence"
end

local function position(source, offset)
  local row, last_line = 0, 0
  for newline in source:sub(1, offset):gmatch("()\n") do
    row = row + 1
    last_line = newline
  end
  return row, offset - last_line
end

local function apply(state, source, edit, newline, empty)
  if
    type(edit) ~= "table"
    or type(edit.start) ~= "number"
    or type(edit["end"]) ~= "number"
    or edit.start < 0
    or edit["end"] < edit.start
    or edit["end"] > #source
    or edit.start % 1 ~= 0
    or edit["end"] % 1 ~= 0
    or type(edit.replacement) ~= "string"
  then
    return nil, "tag helper returned an invalid edit"
  end
  local start_row, start_col = position(source, edit.start)
  local end_row, end_col = position(source, edit["end"])
  local replacement = vim.split(edit.replacement, newline, { plain = true })
  if empty and state.options.eol and replacement[#replacement] == "" then
    table.remove(replacement)
  end
  local ok = pcall(api.nvim_buf_call, state.buf, function()
    -- Close the current undo block without changing the local option's value.
    vim.cmd("noautocmd let &l:undolevels = &l:undolevels")
    api.nvim_buf_set_text(state.buf, start_row, start_col, end_row, end_col, replacement)
  end)
  if not ok then
    return nil, "could not apply the tag edit to the buffer"
  end
  return true
end

local function plan(executable, request, done)
  local output, length = {}, 0
  return vim.system(
    { executable, "--_editor-tags-v1" },
    {
      stdin = request,
      stderr = false,
      stdout = function(err, data)
        if err then
          length = request_limit + 1
        elseif data and length <= request_limit then
          length = length + #data
          if length <= request_limit then
            output[#output + 1] = data
          end
        end
      end,
    },
    vim.schedule_wrap(function(result)
      local ok, response = pcall(vim.json.decode, table.concat(output))
      if result.code ~= 0 or length > request_limit or not ok or type(response) ~= "table" or response.version ~= 1 then
        done(nil, "tag helper failed or is incompatible")
      elseif type(response.error) == "string" then
        done(nil, vim.fn.strtrans(response.error))
      else
        done(response.edit)
      end
    end)
  )
end

--- Replace tags in a clean, saved buffer after checking its on-disk snapshot.
--- Callback receives true on edit, false on no-op, or nil and an error message.
---@param buf integer
---@param executable string
---@param json_args string
---@param done fun(changed: boolean?, err: string?)
function M.edit(buf, executable, json_args, done)
  buf = buf == 0 and api.nvim_get_current_buf() or buf
  if pending[buf] then
    done(nil, "a tag edit is already running for the buffer")
    return
  end
  if not api.nvim_buf_is_loaded(buf) then
    done(nil, "tags require a loaded Markdown file")
    return
  end
  local name, options = api.nvim_buf_get_name(buf), buffer_options(buf)
  if name == "" or options.buftype ~= "" or not options.modifiable or options.readonly or options.undolevels < 0 then
    done(nil, "tags require a named, writable buffer with undo enabled")
    return
  end
  if
    options.binary
    or (options.encoding ~= "" and options.encoding ~= "utf-8")
    or (options.format ~= "unix" and options.format ~= "dos")
  then
    done(nil, "tags require a UTF-8 buffer with LF or CRLF line endings")
    return
  end
  if vim.bo[buf].modified then
    done(nil, "save or reload the buffer before editing tags")
    return
  end
  if #json_args > header_limit then
    done(nil, "tags JSON exceeds 64 KiB")
    return
  end
  local state = { buf = buf, name = name, options = options, tick = api.nvim_buf_get_changedtick(buf) }
  pending[buf] = state
  local function finish(changed, err)
    if pending[buf] == state then
      pending[buf] = nil
      if state.deadline and not state.deadline:is_closing() then
        state.deadline:close()
      end
      done(changed, err)
    end
  end
  uv.fs_lstat(
    name,
    vim.schedule_wrap(function(_, stat)
      if pending[buf] ~= state then
        return
      end
      if not original(state) then
        finish(nil, "buffer changed during tag edit")
        return
      end
      if not stat or stat.type ~= "file" or stat.size > file_limit then
        finish(nil, "tags require a saved regular file of at most 8 MiB")
        return
      end
      local newline = options.format == "dos" and "\r\n" or "\n"
      local count = api.nvim_buf_line_count(buf)
      if api.nvim_buf_get_offset(buf, count) > file_limit + 1 then
        finish(nil, "tag edit buffer exceeds 8 MiB")
        return
      end
      local lines = api.nvim_buf_get_lines(buf, 0, -1, true)
      local empty = stat.size == (options.bom and 3 or 0) and #lines == 1 and lines[1] == ""
      local bytes = (options.bom and "\239\187\191" or "")
        .. table.concat(lines, newline)
        .. (options.eol and not empty and newline or "")
      read_file(
        name,
        stat.size,
        vim.schedule_wrap(function(disk)
          if pending[buf] ~= state then
            return
          end
          if not original(state) then
            finish(nil, "buffer changed during tag edit")
            return
          end
          if disk ~= bytes or not same_file(stat, uv.fs_lstat(name)) then
            finish(nil, "note changed on disk; reload it before editing tags")
            return
          end
          if bytes:find("\0", 1, true) or (options.format == "unix" and bytes:find("\r\n", 1, true)) then
            finish(nil, "tags require plain text with matching LF or CRLF line endings")
            return
          end
          local source, err = header_prefix(lines, newline, options.eol)
          if not source then
            finish(nil, err)
            return
          end
          local request = vim.json.encode({ source = source, tags_json = json_args })
          if #request > request_limit then
            finish(nil, "tag edit request exceeds 1 MiB")
            return
          end
          local started, process = pcall(plan, executable, request, function(edit, failure)
            if pending[buf] ~= state then
              return
            end
            state.process = nil
            if failure then
              finish(nil, failure)
            elseif not original(state) then
              finish(nil, "buffer changed during tag edit")
            elseif not same_file(stat, uv.fs_lstat(name)) then
              finish(nil, "note changed on disk; reload it before editing tags")
            elseif edit == vim.NIL then
              finish(false)
            else
              local changed, apply_error = apply(state, source, edit, newline, empty)
              if changed then
                protect_write(buf, name, stat, bytes)
              end
              finish(changed, apply_error)
            end
          end)
          if started and pending[buf] == state then
            state.process = process
            state.deadline = vim.defer_fn(function()
              if pending[buf] == state then
                pcall(process.kill, process, 9)
                finish(nil, "tag helper timed out")
              end
            end, 10000)
          elseif started then
            pcall(process.kill, process, 9)
          else
            finish(nil, "could not launch the igneous tag helper")
          end
        end)
      )
    end)
  )
end

--- Cancel outstanding previews and prevent edits after plugin teardown.
function M.stop(clear_guards)
  for _, state in pairs(pending) do
    if state.process then
      pcall(state.process.kill, state.process, 9)
    end
    if state.deadline and not state.deadline:is_closing() then
      state.deadline:close()
    end
  end
  pending = {}
  if clear_guards then
    for buf in pairs(guards) do
      clear_guard(buf)
    end
  end
end

return M
