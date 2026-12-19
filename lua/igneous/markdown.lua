local M = {}
local api = vim.api
local max_lines, max_bytes = 2000, 64 * 1024
local heading_query

---Parse a bounded snapshot without changing any integration's buffer parser.
---A missing or unusable Markdown parser returns no snapshot.
---@param buf integer
---@param injections boolean Whether to also parse injected languages.
function M.snapshot(buf, injections)
  if not api.nvim_buf_is_loaded(buf) then
    return
  end
  local line_count = api.nvim_buf_line_count(buf)
  if line_count > max_lines or api.nvim_buf_get_offset(buf, line_count) > max_bytes then
    return
  end

  -- Respect explicit mappings away from Markdown.
  local filetype = vim.bo[buf].filetype
  local language = vim.treesitter.language.get_lang(filetype) or filetype
  if language ~= filetype and language ~= "markdown" then
    return
  end

  local lines = api.nvim_buf_get_lines(buf, 0, -1, false)
  local text = table.concat(lines, "\n") .. "\n"
  local available, parser = pcall(vim.treesitter.get_string_parser, text, "markdown")
  if not available or not parser then
    return
  end
  local parsed, trees = pcall(parser.parse, parser, injections)
  if parsed and trees then
    return { lines = lines, text = text, parser = parser, trees = trees }
  end
end

---Return the first zero-based body row; the line count if there is no body.
function M.body_start(lines)
  if (lines[1] or ""):gsub("^\239\187\191", "") ~= "---" then
    return 0
  end
  for line = 2, #lines do
    if lines[line] == "---" then
      return line
    end
  end
  -- An unclosed header has no trusted Markdown body.
  return #lines
end

---Collect document headings in source order, excluding quote and list contents.
function M.headings(snapshot)
  if not heading_query then
    local available, query = pcall(vim.treesitter.query.parse, "markdown", "[(atx_heading) (setext_heading)] @heading")
    if not available then
      return
    end
    heading_query = query
  end
  local headings = {}
  local body_start = M.body_start(snapshot.lines)
  for _, tree in ipairs(snapshot.trees) do
    for _, heading in heading_query:iter_captures(tree:root(), snapshot.text, body_start, #snapshot.lines) do
      local row = heading:start()
      local parent = heading:parent()
      while parent and parent:type() == "section" do
        parent = parent:parent()
      end
      if row >= body_start and parent and parent:type() == "document" then
        local marker = heading:type() == "atx_heading" and heading:named_child(0)
          or heading:named_child(heading:named_child_count() - 1)
        local level = marker and tonumber(marker:type():match("_h([1-6])_"))
        if level then
          headings[#headings + 1] = { node = heading, level = level }
        end
      end
    end
  end
  return headings
end

return M
