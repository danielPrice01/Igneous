-- At most two inline extmarks per cell slot.
local M = { cell_budget = 1024 }
local display_width = vim.fn.strdisplaywidth
local max_columns, max_width = 32, 240

local function padding(buf, namespace, row, col, width)
  if width > 0 then
    vim.api.nvim_buf_set_extmark(buf, namespace, row, col, {
      virt_text = { { (" "):rep(width) } },
      virt_text_pos = "inline",
      priority = 90,
    })
  end
end

local function read_row(node, line, columns, widths)
  local row, start_col, _, end_col = node:range()
  local cells, start = {}, start_col
  -- Only parser-recognized pipes are separators. Escaped pipes remain cell text.
  local boundaries = {}
  for child in node:iter_children() do
    if child:type() == "|" then
      local _, col = child:start()
      if col == start_col then
        start = col + 1
      else
        boundaries[#boundaries + 1] = col
      end
    end
  end
  if boundaries[#boundaries] ~= end_col - 1 then
    boundaries[#boundaries + 1] = end_col
  end

  local prefix = display_width(line:sub(1, start))
  for i, boundary in ipairs(boundaries) do
    if i > #columns then
      break
    end
    local leading, text, trailing = line:sub(start + 1, boundary):match("^( *)(.-)( *)$")
    local width = display_width(text)
    if widths and widths[row] then
      for col = start, boundary - 1 do
        width = width + (widths[row][col] or 0)
      end
    end
    cells[i] = {
      left_col = start + #leading,
      right_col = boundary - #trailing,
      left = #leading,
      width = width,
      right = #trailing,
    }
    local column = columns[i]
    column.left = math.max(column.left, #leading)
    column.width = math.max(column.width, width)
    column.right = math.max(column.right, #trailing)
    start = boundary + 1
  end
  return { row = row, prefix = prefix, cells = cells }
end

---Align existing cells with inline space extmarks; avoid hiding source or
---inventing cells in short rows. Leave extra cells outside delimiter columns.
---Return the number of cell slots consumed from the buffer's budget.
function M.paint(buf, namespace, node, lines, remaining, widths)
  local delimiter
  for child in node:iter_children() do
    if child:type() == "pipe_table_delimiter_row" then
      delimiter = child
      break
    end
  end
  if not delimiter then
    return 0
  end

  local columns = {}
  for cell in delimiter:iter_children() do
    if cell:type() == "pipe_table_delimiter_cell" then
      local left, right = false, false
      for marker in cell:iter_children() do
        left = left or marker:type() == "pipe_table_align_left"
        right = right or marker:type() == "pipe_table_align_right"
      end
      columns[#columns + 1] = { left = 0, width = 0, right = 0, align = right and (left and "center" or "right") }
    end
  end
  if #columns == 0 or #columns > max_columns then
    return 0
  end

  -- Count even missing slots in ragged rows. Check before measuring cells
  -- so a large table costs neither per-cell allocation nor partial padding.
  local first, _, last, end_col = node:range()
  local slots = (last - first + (end_col > 0 and 1 or 0)) * #columns
  if slots > remaining then
    return 0
  end

  local rows, prefix = {}, 0
  for child in node:iter_children() do
    local kind = child:type()
    if kind == "pipe_table_header" or kind == "pipe_table_delimiter_row" or kind == "pipe_table_row" then
      local row, _, end_row = child:range()
      local line = lines[row + 1]
      -- Tabs depend on window settings and on the padding to their left.
      if row ~= end_row or #line > max_width * 4 or line:find("%c") then
        return 0
      end
      local parsed = read_row(child, line, columns, widths)
      prefix = math.max(prefix, parsed.prefix)
      rows[#rows + 1] = parsed
    end
  end

  local width = prefix
  for _, column in ipairs(columns) do
    width = width + column.left + column.width + column.right + 1
  end
  if width > max_width then
    return 0
  end

  for _, row in ipairs(rows) do
    for i, cell in ipairs(row.cells) do
      local column = columns[i]
      local gap = column.width - cell.width
      local before = column.align == "right" and gap or (column.align == "center" and math.floor(gap / 2) or 0)
      local prefix_pad = i == 1 and prefix - row.prefix or 0
      padding(buf, namespace, row.row, cell.left_col, column.left - cell.left + before + prefix_pad)
      padding(buf, namespace, row.row, cell.right_col, column.right - cell.right + gap - before)
    end
  end
  return slots
end

return M
