local api = vim.api
local file = require("igneous.file")
---@type table
local uv = vim.uv
local M = {}
local scratch

function M.active()
  return scratch == api.nvim_get_current_buf()
end

function M.close()
  local buf = scratch
  scratch = nil
  if buf and api.nvim_buf_is_valid(buf) and vim.bo[buf].buftype == "nofile" and not vim.bo[buf].modified then
    pcall(api.nvim_buf_delete, buf, {})
  end
end

local function excerpt(bytes, item)
  local target = item.line or 1
  local start = math.max(1, target - 4)
  local lines = {}
  local number = 0
  for line in vim.gsplit(bytes, "\n", { plain = true }) do
    number = number + 1
    if number >= start then
      line = line:gsub("\r$", "")
      if number == target and item.text and line ~= item.text then
        return
      end
      local clipped = vim.fn.strcharpart(line, 0, 240)
      lines[#lines + 1] = #clipped < #line and clipped .. "…" or line
      if #lines == 9 then
        break
      end
    end
  end
  if number >= target then
    return lines, target - start + 1
  end
end

--- Share one disposable, read-only text split across explicit previews.
function M.split(lines, row, current, report)
  M.close()
  if not current() then
    return
  end
  local buf = api.nvim_create_buf(false, true)
  scratch = buf
  local opts = { buf = buf }
  api.nvim_set_option_value("bufhidden", "wipe", opts)
  api.nvim_set_option_value("modeline", false, opts)
  api.nvim_buf_set_lines(buf, 0, -1, true, lines)
  api.nvim_set_option_value("modifiable", false, opts)
  api.nvim_set_option_value("readonly", true, opts)
  if not current() then
    M.close()
    return
  end
  local ok, win = pcall(api.nvim_open_win, buf, true, { split = "below", height = math.min(12, #lines) })
  if not ok then
    M.close()
    report("could not open preview split")
  elseif api.nvim_win_is_valid(win) and api.nvim_win_get_buf(win) == buf then
    api.nvim_win_set_cursor(win, { row, 0 })
  end
end

--- Display literal saved text only after revalidating the selection and file.
function M.show(filename, stat, item, current, unchanged, report)
  if stat.size > 256 * 1024 then
    report("note exceeds the 256 KiB preview limit")
    return
  end
  file.read(
    filename,
    stat,
    vim.schedule_wrap(function(bytes)
      if not current() or not unchanged() then
        return
      end
      if
        not bytes
        or #bytes ~= stat.size
        or bytes:find("\0", 1, true)
        or not file.same_file(stat, uv.fs_lstat(filename))
      then
        report("cannot preview unreadable or changed note")
        return
      end
      local lines, row = excerpt(bytes:gsub("\r?\n$", ""), item)
      if not lines then
        report("the matching line changed after search")
        return
      end
      M.split(lines, row, current, report)
    end)
  )
end

return M
