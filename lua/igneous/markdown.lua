local M = {}
local api = vim.api
local max_lines, max_bytes = 2000, 64 * 1024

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

return M
