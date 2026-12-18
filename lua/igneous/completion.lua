local M = {}
local api = vim.api

--- Locate an unfinished link destination ending at the current byte column.
--- The native completion API replaces only the text before the cursor.
function M.context(line, column)
  local prefix, suffix = line:sub(1, column), line:sub(column + 1)
  local opening, _, query = prefix:find("%[%[([^%[%]|]*)$")
  local wiki = opening ~= nil
  if not wiki then
    opening, _, query = prefix:find("%[[^%[%]]*%]%(([^()%[%]]*)$")
  end
  if not opening then
    return nil
  end
  local escaped = prefix:sub(1, opening - 1):match("\\+$")
  if (escaped and #escaped % 2 ~= 0) or (opening > 1 and prefix:sub(opening - 1, opening - 1) == "!") then
    return nil
  end
  local target, fragment = query:match("^([^#]*)#([^#]*)$")
  if query:find("#", 1, true) and not fragment then
    return nil
  end
  local closing = (wiki and (suffix:sub(1, 2) == "]]" or suffix:sub(1, 1) == "|"))
    or (not wiki and suffix:sub(1, 1) == ")")
  if suffix ~= "" and not closing and not (not fragment and suffix:sub(1, 1) == "#") then
    return nil
  end
  query = fragment or query
  return {
    start = column - #query + 1,
    query = query,
    opening = opening - 1,
    target = target,
    wiki = wiki,
  }
end

--- Check a bounded snapshot in the existing Markdown grammars. The link
--- may be incomplete, so check that its opener is ordinary inline text.
function M.in_markdown(buf, row, column)
  local count = api.nvim_buf_line_count(buf)
  if count > 2000 or api.nvim_buf_get_offset(buf, count) > 64 * 1024 then
    return false
  end
  local source = table.concat(api.nvim_buf_get_lines(buf, 0, -1, false), "\n") .. "\n"
  local available, parser = pcall(vim.treesitter.get_string_parser, source, "markdown")
  if not available or not parser then
    return false
  end
  local parsed, trees = pcall(parser.parse, parser, true)
  if not parsed or not trees or not trees[1] then
    return false
  end
  local block = trees[1]:root():named_descendant_for_range(row, column, row, column + 1)
  if not block or block:type() ~= "inline" then
    return false
  end
  local inline = parser:children().markdown_inline
  local tree = inline and inline:tree_for_range({ row, column, row, column + 1 })
  if not tree then
    return false
  end
  local node = tree:root():named_descendant_for_range(row, column, row, column + 1)
  while node do
    if node:type() == "code_span" then
      return false
    end
    node = node:parent()
  end
  return true
end

--- Translate validated backend candidates to native completion items.
function M.items(result, heading)
  if type(result) ~= "table" or not vim.islist(result.items) then
    return nil
  end
  local items = {}
  for _, item in ipairs(result.items) do
    if
      type(item) ~= "table"
      or type(item.destination) ~= "string"
      or not item.destination:match("^[%w._~/%-%%]+$")
      or type(item.path) ~= "string"
      or type(item.title) ~= "string"
    then
      return nil
    end
    items[#items + 1] = {
      word = item.destination,
      abbr = vim.fn.strtrans(heading and item.title or item.path),
      menu = vim.fn.strtrans(heading and item.path or item.title),
    }
  end
  return items
end

return M
