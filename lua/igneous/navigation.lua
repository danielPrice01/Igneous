local api = vim.api
local file = require("igneous.file")
---@type table
local uv = vim.uv
local M = {}

local problems = {
  invalid_destination = "invalid link destination",
  escapes_workspace = "the link escapes the workspace",
  missing_note = "the linked note was not found",
  ambiguous_note = "ambiguous note; use a more specific link",
  missing_heading = "the linked heading was not found",
  ambiguous_heading = "ambiguous heading; use a unique heading ID",
}

local function matches(buf, expected)
  if not api.nvim_buf_is_loaded(buf) then
    return false
  end
  local bo = vim.bo[buf]
  if bo.modified or bo.binary or (bo.fileencoding ~= "" and bo.fileencoding ~= "utf-8") then
    return false
  end
  local newline = ({ unix = "\n", dos = "\r\n" })[bo.fileformat]
  local count = api.nvim_buf_line_count(buf)
  if not newline or api.nvim_buf_get_offset(buf, count) > #expected + 1 then
    return false
  end
  local lines = api.nvim_buf_get_lines(buf, 0, -1, true)
  local prefix = bo.bomb and "\239\187\191" or ""
  local empty = expected == prefix and #lines == 1 and lines[1] == ""
  return prefix .. table.concat(lines, newline) .. (bo.endofline and not empty and newline or "") == expected
end

--- Validate the reply and ensure that the source cursor was resolved against
--- the text shown by Neovim.
function M.target(result, source, buf)
  if result == vim.NIL then
    return nil, "no local link under the cursor"
  end
  if type(result) ~= "table" then
    return nil, "backend sent an invalid link result"
  end
  if type(result.problem) == "string" and problems[result.problem] then
    return nil, problems[result.problem]
  end
  local path, heading = result.path, result.heading_line
  if
    type(path) ~= "string"
    or type(result.source_text) ~= "string"
    or (heading ~= vim.NIL and (type(heading) ~= "number" or heading < 1 or heading % 1 ~= 0))
  then
    return nil, "backend sent an invalid link position"
  end
  if not matches(buf, result.source_text) then
    return nil, "source buffer differs from the saved note; reload it before following a link"
  end
  local line, text
  if heading ~= vim.NIL then
    line = heading
    text = path == source and result.source_text or result.target_text
    if type(text) ~= "string" then
      return nil, "backend sent no text for the linked heading"
    end
  end
  return { path = path, line = line, text = text, source_text = result.source_text }
end

local function verify_disk(name, expected, done)
  uv.fs_lstat(
    name,
    vim.schedule_wrap(function(_, stat)
      local canonical = stat and stat.type == "file" and uv.fs_realpath(name)
      if not canonical or stat.size ~= #expected or vim.fs.normalize(canonical, { expand_env = false }) ~= name then
        done(nil)
        return
      end
      file.read(
        name,
        stat,
        vim.schedule_wrap(function(bytes)
          done(bytes == expected and file.same_file(stat, uv.fs_lstat(name)) and stat or nil)
        end)
      )
    end)
  )
end

local function open_note(win, filename, target, request, source_stat, target_stat)
  local report_error = request.report_error
  local function still_matches_disk()
    if not file.same_file(source_stat, uv.fs_lstat(request.source)) then
      report_error("source note changed on disk during navigation")
      return false
    end
    if target_stat and not file.same_file(target_stat, uv.fs_lstat(filename)) then
      report_error("target note changed on disk during navigation")
      return false
    end
    return request.unchanged()
  end
  local ok, buf = pcall(vim.fn.bufadd, filename)
  if not ok or buf == 0 then
    report_error("could not open the linked note")
    return
  end
  local function same_name()
    return api.nvim_buf_is_valid(buf)
      and vim.fs.normalize(api.nvim_buf_get_name(buf), { expand_env = false }) == filename
  end
  if not request.still_selected() or not same_name() or not still_matches_disk() then
    return
  end
  local loaded = pcall(vim.fn.bufload, buf)
  if not request.still_selected() then
    return
  end
  if not loaded or not same_name() or not api.nvim_buf_is_loaded(buf) then
    report_error("could not load the linked note")
    return
  end
  if not still_matches_disk() then
    return
  end
  if target.line and (not matches(buf, target.text) or target.line > api.nvim_buf_line_count(buf)) then
    report_error("target buffer differs from the saved heading; save or reload it before following the link")
    return
  end
  if not pcall(api.nvim_win_set_buf, win, buf) then
    report_error("could not open the linked note")
    return
  end
  if
    request.configured()
    and api.nvim_get_current_win() == win
    and api.nvim_get_current_buf() == buf
    and same_name()
  then
    if target.line and matches(buf, target.text) and still_matches_disk() then
      api.nvim_win_set_cursor(win, { target.line, 0 })
    end
    api.nvim_set_option_value("buflisted", true, { buf = buf })
  end
end

--- Recheck the texts from the resolver before loading the filename literally.
function M.open(win, filename, target, request)
  verify_disk(request.source, target.source_text, function(source_stat)
    if not request.still_selected() then
      return
    end
    if not source_stat then
      request.report_error("source note changed on disk during navigation")
    elseif target.text and filename ~= request.source then
      verify_disk(filename, target.text, function(target_stat)
        if not request.still_selected() then
          return
        end
        if target_stat then
          open_note(win, filename, target, request, source_stat, target_stat)
        else
          request.report_error("target note changed on disk during navigation")
        end
      end)
    else
      open_note(win, filename, target, request, source_stat)
    end
  end)
end

return M
