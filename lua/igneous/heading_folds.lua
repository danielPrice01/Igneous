local M = {}
local api = vim.api
local markdown = require("igneous.markdown")
local recent

local function fold_levels(buf)
  local snapshot = markdown.snapshot(buf, false)
  if not snapshot then
    return {}
  end
  local parsed = markdown.headings(snapshot)
  if not parsed then
    return {}
  end
  local headings = {}
  for _, heading in ipairs(parsed) do
    local row = heading.node:start()
    headings[row + 1] = heading.level
  end

  local stack, levels = {}, {}
  for line = 1, #snapshot.lines do
    local level = headings[line]
    if level then
      while #stack > 0 and stack[#stack] >= level do
        stack[#stack] = nil
      end
      stack[#stack + 1] = level
      levels[line] = ">" .. #stack
    else
      levels[line] = #stack
    end
  end
  return levels
end

---Compute a heading-only fold level for the window's user-selected foldexpr.
---Keep one memoized line-level snapshot; Neovim owns all window fold state.
function M.foldexpr()
  local buf = api.nvim_get_current_buf()
  local tick = api.nvim_buf_get_changedtick(buf)
  local filetype = vim.bo[buf].filetype
  if not recent or recent.buf ~= buf or recent.tick ~= tick or recent.filetype ~= filetype then
    local ok, levels = pcall(fold_levels, buf)
    recent = { buf = buf, tick = tick, filetype = filetype, levels = ok and levels or {} }
  end
  return recent.levels[vim.v.lnum] or 0
end

return M
