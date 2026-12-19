local M = {}

local api = vim.api
local namespace = api.nvim_create_namespace("igneous.render")
local parse_query = vim.treesitter.query.parse
local markdown = require("igneous.markdown")

---@class IgneousRenderOptions
---@field reading_view? boolean
---@field render_math? boolean
---@field render_tables? boolean
---@field render_code? boolean

local block_source = [[
  (atx_heading (atx_h1_marker)) @markup.heading.1
  (atx_heading (atx_h2_marker)) @markup.heading.2
  (atx_heading (atx_h3_marker)) @markup.heading.3
  (atx_heading (atx_h4_marker)) @markup.heading.4
  (atx_heading (atx_h5_marker)) @markup.heading.5
  (atx_heading (atx_h6_marker)) @markup.heading.6
  (setext_heading (setext_h1_underline)) @markup.heading.1
  (setext_heading (setext_h2_underline)) @markup.heading.2

  [(list_marker_dot) (list_marker_parenthesis)] @markup.list
  [(list_marker_plus) (list_marker_minus) (list_marker_star)] @bullet
  (block_quote) @markup.quote
  (block_quote_marker) @quote_marker
  (thematic_break) @punctuation.special

  (code_fence_content) @fenced
  (indented_code_block) @markup.raw.block
  (fenced_code_block_delimiter) @markup.raw
  (info_string) @Label
  (link_reference_definition (link_label) @definition)
]]

local inline_source = [[
  (emphasis) @markup.italic
  (strong_emphasis) @markup.strong
  (strikethrough) @markup.strikethrough
  (inline_link (link_text) @markup.link.label)
  (inline_link (link_destination) @markup.link.url)
  [(uri_autolink) (email_autolink)] @markup.link.url
  [(full_reference_link) (collapsed_reference_link) (shortcut_link)] @reference
]]

local reading_source = [[
  [(emphasis_delimiter) (code_span_delimiter)] @hide
  (inline_link ["[" "]" "(" (link_destination) ")"] @hide)
  (html_tag) @tag
]]

local block_query, inline_query, reading_query
local table_query, math_query

local function optional_query(language, source)
  -- Trees supplied by distributions or plugins can have different grammars.
  local ok, query = pcall(parse_query, language, source)
  return ok and query or false
end

local function highlight(buf, node, group, priority, heading_lines)
  local row, col, end_row, end_col = node:range()
  -- Line highlights include the end row even when the syntax node ends at
  -- column zero of the next paragraph. Keep the band on the heading itself.
  if heading_lines and end_col == 0 and end_row > row then
    end_col = #heading_lines[end_row]
    end_row = end_row - 1
  end
  api.nvim_buf_set_extmark(buf, namespace, row, col, {
    end_row = end_row,
    end_col = end_col,
    hl_group = group,
    line_hl_group = heading_lines and "CursorLine" or nil,
    priority = priority,
  })
end

-- Highlight the marker cell without obscuring native overlays or conceal text.
local function marker(buf, node, group)
  local row, col = node:start()
  api.nvim_buf_set_extmark(buf, namespace, row, col, {
    end_row = row,
    end_col = col + 1,
    hl_group = group,
    priority = 90,
  })
end

-- Anchor replacements to the parser's original byte ranges. Inline virtual
-- text makes room for the replacement without covering adjacent source.
local function replacements(buf, lines, widths)
  return function(row, col, last, text, group)
    if widths and lines[row + 1]:find("|", 1, true) then
      local raw = lines[row + 1]:sub(col + 1, last)
      widths[row] = widths[row] or {}
      widths[row][col] = vim.fn.strdisplaywidth(text or "") - vim.fn.strdisplaywidth(raw)
    end
    api.nvim_buf_set_extmark(buf, namespace, row, col, {
      end_col = last,
      conceal = "",
      virt_text = text and { { text, group } } or nil,
      virt_text_pos = text and "inline" or nil,
      priority = 110,
    })
  end
end

local function heading_marker(node, line, level, replace)
  local first = node:named_child(0)
  local row, col, _, last = first:range()
  if node:type() == "atx_heading" then
    replace(row, col, last, "H" .. level, "Title")
    local closing = line:find("%s#+%s*$", last + 1)
    if closing then
      replace(row, closing - 1, #line)
    end
  else
    replace(row, col, col, "H" .. level .. " ", "Title")
    local underline = node:named_child(node:named_child_count() - 1)
    local r, c, _, e = underline:range()
    replace(r, c, e)
  end
end

local function reference_key(label)
  local normalized = label:gsub("%s+", " ")
  return vim.fn.tolower(vim.trim(normalized))
end

--- Remove only the renderer's decorations from a loaded buffer.
function M.clear(buf)
  if api.nvim_buf_is_loaded(buf) then
    api.nvim_buf_clear_namespace(buf, namespace, 0, -1)
  end
end

--- Replace the renderer's decorations from the buffer's Markdown syntax trees.
--- Missing parsers degrade to source or block-only rendering.
---@param buf integer
---@param options? IgneousRenderOptions
function M.paint(buf, options)
  M.clear(buf)
  local snapshot = markdown.snapshot(buf, true)
  if not snapshot then
    return
  end
  local source, parser = snapshot.text, snapshot.parser

  block_query = block_query or parse_query("markdown", block_source)
  local definitions = {}
  local fenced = options and options.render_code and not vim.b[buf].ts_highlight and {} or nil
  local tables = options and options.render_tables and require("igneous.render_table") or nil
  local widths = tables and {} or nil
  local replace = options and options.reading_view and replacements(buf, snapshot.lines, widths) or nil
  if tables and table_query == nil then
    table_query = optional_query("markdown", "(pipe_table) @table")
  end
  for _, tree in ipairs(snapshot.trees) do
    for id, node in block_query:iter_captures(tree:root(), source) do
      local capture = block_query.captures[id]
      if capture == "definition" then
        local text = vim.treesitter.get_node_text(node, source)
        definitions[reference_key(text:sub(2, -2))] = true
      elseif capture:find("^markup%.heading%.") then
        highlight(buf, node, "@" .. capture, 90, snapshot.lines)
        if replace then
          heading_marker(node, snapshot.lines[node:start() + 1], capture:sub(-1), replace)
        end
      elseif capture == "bullet" then
        marker(buf, node, "@markup.list")
      elseif capture == "quote_marker" then
        marker(buf, node, "@punctuation.special")
      elseif capture == "fenced" then
        highlight(buf, node, "@markup.raw.block", 90)
        if fenced then
          local parent = node:parent()
          local closing = parent and parent:named_child(parent:named_child_count() - 1)
          if closing and closing:type() == "fenced_code_block_delimiter" then
            local first, _, start_byte = node:start()
            local last, end_col, end_byte = node:end_()
            local region = { start_byte = start_byte, end_byte = end_byte }
            if end_col == 0 then
              last = last - 1
            end
            for row = first, last do
              fenced[row] = region
            end
          end
        end
      else
        -- Structural accents sit below default Tree-sitter syntax highlights.
        highlight(buf, node, "@" .. capture, 90)
      end
    end
  end

  -- Measure table cells after inline formatting has determined display widths.
  local function align_tables()
    if tables and table_query then
      local remaining = tables.cell_budget
      for _, tree in ipairs(snapshot.trees) do
        for _, node in table_query:iter_captures(tree:root(), source) do
          remaining = remaining - tables.paint(buf, namespace, node, snapshot.lines, remaining, widths)
          if remaining == 0 then
            return
          end
        end
      end
    end
  end

  if fenced and next(fenced) then
    require("igneous.render_code").paint(buf, namespace, parser, source, fenced)
  end

  -- Do not add Markdown accents inside fenced examples, which may have their
  -- own Markdown language subtree.
  local inline = parser:children().markdown_inline
  if not inline then
    align_tables()
    return replace ~= nil
  end
  inline_query = inline_query or parse_query("markdown_inline", inline_source)
  if options and options.render_math and math_query == nil then
    math_query = optional_query("markdown_inline", "(latex_block) @math")
  end
  if replace and reading_query == nil then
    reading_query = optional_query("markdown_inline", reading_source)
  end
  for _, tree in ipairs(inline:trees()) do
    if replace and reading_query then
      local open
      for id, node in reading_query:iter_captures(tree:root(), source) do
        local row, col, last_row, last = node:range()
        if reading_query.captures[id] == "hide" then
          if row == last_row then
            replace(row, col, last)
          end
        else
          local tag = vim.treesitter.get_node_text(node, source):lower()
          if tag == "<u>" then
            open = { row, col, last }
          elseif tag == "</u>" and open and open[1] == row then
            replace(row, open[2], open[3])
            replace(row, col, last)
            api.nvim_buf_set_extmark(buf, namespace, row, open[3], { end_col = col, hl_group = "Underlined" })
            open = nil
          end
        end
      end
    end
    for id, node in inline_query:iter_captures(tree:root(), source) do
      local capture = inline_query.captures[id]
      if capture == "reference" then
        local label = node:named_child(1)
        local text_node = node:named_child(0)
        if text_node then
          local label_text = label and vim.treesitter.get_node_text(label, source):sub(2, -2)
            or vim.treesitter.get_node_text(text_node, source)
          local row, col, last_row, last = node:range()
          local line = snapshot.lines[row + 1]
          if
            replace
            and node:type() == "shortcut_link"
            and row == last_row
            and line:sub(col, col) == "["
            and line:sub(last + 1, last + 1) == "]"
          then
            replace(row, col - 1, col + 1)
            replace(row, last - 1, last + 1)
            highlight(buf, text_node, "@markup.link.label", 100)
          elseif definitions[reference_key(label_text)] then
            highlight(buf, text_node, "@markup.link.label", 100)
          end
        end
      else
        highlight(buf, node, "@" .. capture, 100)
      end
    end
    if options and options.render_math and math_query then
      local ranges
      for _, node in math_query:iter_captures(tree:root(), source) do
        ranges = ranges or tree:included_ranges(true)
        if require("igneous.render_math").paint(node, source, ranges, replace) then
          highlight(buf, node, "@markup.math", 90)
        end
      end
    end
  end
  align_tables()
  return replace ~= nil
end

return M
