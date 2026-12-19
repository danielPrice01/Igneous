local api = vim.api
local file = require("igneous.file")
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
    if not file.same_file(stat, uv.fs_lstat(name)) then
      return false
    end
    local fd = uv.fs_open(name, file.read_flags(), 0)
    if not fd then
      return false
    end
    local bytes = file.same_file(stat, uv.fs_fstat(fd)) and uv.fs_read(fd, stat.size + 1, 0)
    return uv.fs_close(fd) and bytes == original_bytes and file.same_file(stat, uv.fs_lstat(name))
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

local function valid_edit(source, edit)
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
    return false
  end
  return true
end

local function apply(state, source, edit, newline, empty)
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

local function prepare(buf, executable, json_args, done)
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
      file.read(
        name,
        stat,
        vim.schedule_wrap(function(disk)
          if pending[buf] ~= state then
            return
          end
          if not original(state) then
            finish(nil, "buffer changed during tag edit")
            return
          end
          if disk ~= bytes or not file.same_file(stat, uv.fs_lstat(name)) then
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
            elseif not file.same_file(stat, uv.fs_lstat(name)) then
              finish(nil, "note changed on disk; reload it before editing tags")
            elseif edit == vim.NIL then
              finish(false)
            elseif not valid_edit(source, edit) then
              finish(nil, "tag helper returned an invalid edit")
            else
              finish({
                diff = vim.fn.strtrans(name)
                  .. "\n- "
                  .. vim.fn.strtrans(source:sub(edit.start + 1, edit["end"]))
                  .. "\n+ "
                  .. vim.fn.strtrans(edit.replacement),
                valid = function()
                  return original(state) and file.same_file(stat, uv.fs_lstat(name))
                end,
                commit = function()
                  local changed, apply_error = apply(state, source, edit, newline, empty)
                  if changed then
                    protect_write(buf, name, stat, bytes)
                  end
                  return changed, apply_error
                end,
              })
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

--- Replace tags in a clean, saved buffer after checking its on-disk snapshot.
--- Callback receives true on edit, false on no-op, or nil and an error message.
---@param buf integer
---@param executable string
---@param json_args string
---@param done fun(changed: boolean?, err: string?)
function M.edit(buf, executable, json_args, done)
  prepare(buf, executable, json_args, function(change, err)
    if not change then
      done(change, err)
      return
    end
    done(change.commit())
  end)
end

--- Preview an explicit list of saved Markdown buffers before changing any.
function M.bulk(args, executable, eligible)
  local function report(message)
    vim.notify("Igneous: " .. message)
  end
  local ids, json = args:match("^([0-9,]+)%s+(.+)$")
  if not ids or #args > header_limit then
    return report("use :IgneousBulkTags 1,2 JSON_ARRAY (64 KiB maximum)")
  end
  local buffers, seen = {}, {}
  for id in vim.gsplit(ids, ",", { plain = true }) do
    local buf = tonumber(id)
    if not buf or buf < 1 or buf > 2147483647 or seen[buf] or #buffers >= 8 then
      return report("choose up to eight distinct positive buffer numbers")
    end
    if not eligible(buf) then
      return report("choose loaded Markdown buffers")
    end
    buffers[#buffers + 1] = buf
    seen[buf] = true
  end
  local generation = pending
  local changes, preview = {}, {}
  local function confirm()
    if #changes == 0 then
      return report("tags already match")
    end
    for _, change in ipairs(changes) do
      if not change.valid() then
        return report("a note changed before preview")
      end
    end
    local choice =
      vim.fn.confirm("Replace tags in these buffers?\n" .. table.concat(preview, "\n"), "&Cancel\n&Apply", 1)
    if generation ~= pending or choice ~= 2 then
      return report("bulk tag edit canceled")
    end
    for _, change in ipairs(changes) do
      if not change.valid() then
        return report("a note changed during preview")
      end
    end
    for i, change in ipairs(changes) do
      if generation ~= pending or not change.valid() or not change.commit() then
        return report(("%d applied before failure. Undo each changed buffer before retrying."):format(i - 1))
      end
    end
    report(("%d applied. Review and save each buffer individually."):format(#changes))
  end
  local function next_buffer(i)
    if i > #buffers then
      return confirm()
    end
    local buf = buffers[i]
    if not eligible(buf) then
      return report("a buffer changed before preview")
    end
    prepare(buf, executable, json, function(change, err)
      if err then
        return report(err)
      end
      if change then
        changes[#changes + 1] = change
        preview[#preview + 1] = ("%d %s"):format(buf, change.diff)
      end
      next_buffer(i + 1)
    end)
  end
  next_buffer(1)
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
