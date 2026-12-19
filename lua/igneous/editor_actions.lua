local M = {}
local api = vim.api
local markdown = require("igneous.markdown")
local task_query

local function warn(message)
  vim.notify("Igneous: " .. message, vim.log.levels.WARN)
end

local function undo_boundary()
  vim.cmd("noautocmd let &l:undolevels = &l:undolevels")
end

function M.toggle_checkbox(buf, row)
  if vim.bo[buf].readonly or not vim.bo[buf].modifiable or vim.o.undolevels < 0 then
    warn("checkbox toggling needs a writable buffer with undo enabled")
    return
  end
  local snapshot = markdown.snapshot(buf, false)
  if not snapshot then
    warn("Markdown parsing is unavailable for this buffer")
    return
  end
  if row < markdown.body_start(snapshot.lines) then
    warn("checkbox toggling does not edit frontmatter")
    return
  end
  if not task_query then
    local available, query = pcall(
      vim.treesitter.query.parse,
      "markdown",
      "(list_item [(task_list_marker_unchecked) (task_list_marker_checked)] @marker)"
    )
    if not available then
      warn("this Markdown parser does not support task markers")
      return
    end
    task_query = query
  end
  for _, tree in ipairs(snapshot.trees) do
    for _, node in task_query:iter_captures(tree:root(), snapshot.text, row, row + 1) do
      local start_row, col, end_row, end_col = node:range()
      if start_row == row and end_row == row then
        local token = snapshot.lines[row + 1]:sub(col + 1, end_col)
        local unchecked = token == "[ ]" or token == "[\t]"
        if unchecked or token == "[x]" or token == "[X]" then
          -- Keep this explicit edit separate from adjoining scripted edits.
          undo_boundary()
          api.nvim_buf_set_text(buf, row, col + 1, row, col + 2, { unchecked and "x" or " " })
          undo_boundary()
          return
        end
      end
    end
  end
  vim.notify("Igneous: no Markdown checkbox on the current line")
end

function M.toc(buf, win, current)
  local snapshot = markdown.snapshot(buf, false)
  local headings = snapshot and markdown.headings(snapshot)
  if not snapshot or not headings then
    warn("Markdown parsing is unavailable for this buffer")
    return
  elseif #headings == 0 then
    vim.notify("Igneous: no document headings")
    return
  end

  local items = {}
  for _, heading in ipairs(headings) do
    local content = heading.node:field("heading_content")[1]
    local text = content and vim.treesitter.get_node_text(content, snapshot.text) or ""
    -- The block grammar includes optional ATX closing hashes in heading_content.
    if heading.node:type() == "atx_heading" then
      text = (" " .. text):gsub("[ \t]+#+[ \t]*$", "")
    end
    text = vim.trim(text:gsub("\n[ \t]*", " "))
    local row = heading.node:start()
    items[#items + 1] = { level = heading.level, line = row + 1, text = text ~= "" and text or "(untitled)" }
  end
  local chosen = false
  vim.ui.select(items, {
    prompt = "Igneous headings",
    format_item = function(item)
      return ("%sH%d %s (line %d)"):format(
        ("  "):rep(item.level - 1),
        item.level,
        vim.fn.strtrans(item.text),
        item.line
      )
    end,
  }, function(item)
    if chosen then
      return
    end
    chosen = true
    if item and current() and vim.tbl_contains(items, item) then
      api.nvim_win_set_cursor(win, { item.line, 0 })
    end
  end)
end

return M
