local M = {}
local api = vim.api
local markdown = require("igneous.markdown")
local query
local recent

local function top_level(heading)
  local parent = heading:parent()
  while parent and parent:type() == "section" do
    parent = parent:parent()
  end
  return parent and parent:type() == "document"
end

local function fold_levels(buf)
  local snapshot = markdown.snapshot(buf, false)
  if not snapshot then
    return {}
  end
  query = query or vim.treesitter.query.parse("markdown", "[(atx_heading) (setext_heading)] @heading")
  local headings = {}
  for _, tree in ipairs(snapshot.trees) do
    for _, heading in query:iter_captures(tree:root(), snapshot.text) do
      if top_level(heading) then
        local marker = heading:type() == "atx_heading" and heading:named_child(0)
          or heading:named_child(heading:named_child_count() - 1)
        local level = marker and tonumber(marker:type():match("_h([1-6])_"))
        if level then
          local row = heading:start()
          headings[row + 1] = level
        end
      end
    end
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
