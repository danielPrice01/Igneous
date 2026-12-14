local M = {}

local api = vim.api
local namespace = api.nvim_create_namespace("igneous.render")
local parse_query = vim.treesitter.query.parse
local max_lines, max_bytes = 2000, 64 * 1024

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

  [(code_fence_content) (indented_code_block)] @markup.raw.block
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

local block_query, inline_query

local function highlight(buf, node, group, priority)
  local row, col, end_row, end_col = node:range()
  api.nvim_buf_set_extmark(buf, namespace, row, col, {
    end_row = end_row,
    end_col = end_col,
    hl_group = group,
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
function M.paint(buf)
  if not api.nvim_buf_is_loaded(buf) then
    return
  end
  M.clear(buf)

  -- Whole-buffer parsing and decoration run on the editor thread.
  local lines = api.nvim_buf_line_count(buf)
  if lines > max_lines or api.nvim_buf_get_offset(buf, lines) > max_bytes then
    return
  end

  -- Respect explicit filetype mappings away from Markdown. Parse a bounded
  -- snapshot so rendering never replaces another integration's buffer parser.
  local filetype = vim.bo[buf].filetype
  local language = vim.treesitter.language.get_lang(filetype) or filetype
  if language ~= filetype and language ~= "markdown" then
    return
  end

  local source = table.concat(api.nvim_buf_get_lines(buf, 0, -1, false), "\n") .. "\n"
  local available, parser = pcall(vim.treesitter.get_string_parser, source, "markdown")
  if not available or not parser then
    return
  end
  local parsed, trees = pcall(parser.parse, parser, true)
  if not parsed or not trees then
    return
  end

  block_query = block_query or parse_query("markdown", block_source)
  local definitions = {}
  for _, tree in ipairs(trees) do
    for id, node in block_query:iter_captures(tree:root(), source) do
      local capture = block_query.captures[id]
      if capture == "definition" then
        local text = vim.treesitter.get_node_text(node, source)
        definitions[reference_key(text:sub(2, -2))] = true
      elseif capture == "bullet" then
        marker(buf, node, "@markup.list")
      elseif capture == "quote_marker" then
        marker(buf, node, "@punctuation.special")
      else
        -- Structural accents sit below default Tree-sitter syntax highlights.
        highlight(buf, node, "@" .. capture, 90)
      end
    end
  end

  -- Do not add Markdown accents inside fenced examples, which may have their
  -- own Markdown language subtree.
  local inline = parser:children().markdown_inline
  if not inline then
    return
  end
  inline_query = inline_query or parse_query("markdown_inline", inline_source)
  for _, tree in ipairs(inline:trees()) do
    for id, node in inline_query:iter_captures(tree:root(), source) do
      local capture = inline_query.captures[id]
      if capture == "reference" then
        local label = node:named_child(1)
        local text_node = node:named_child(0)
        if text_node then
          local label_text = label and vim.treesitter.get_node_text(label, source):sub(2, -2)
            or vim.treesitter.get_node_text(text_node, source)
          if definitions[reference_key(label_text)] then
            highlight(buf, text_node, "@markup.link.label", 100)
          end
        end
      else
        highlight(buf, node, "@" .. capture, 100)
      end
    end
  end
end

return M
