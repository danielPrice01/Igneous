local M = {}

M.titles = {
  documents = "Igneous documents",
  grep = "Igneous grep",
  labels = "Igneous labels",
  backlinks = "Igneous backlinks",
  related = "Igneous related notes",
}

function M.format(item)
  local text = vim.fn.strtrans
  if item.tag then
    return text(item.tag)
  elseif item.line then
    return ("%s:%d: %s"):format(text(item.path), item.line, text(item.text))
  elseif item.score then
    local reasons = {}
    if #item.shared_tags > 0 then
      reasons[#reasons + 1] = "tags: " .. text(table.concat(item.shared_tags, ", "))
    end
    if item.incoming then
      reasons[#reasons + 1] = "incoming"
    end
    if item.outgoing then
      reasons[#reasons + 1] = "outgoing"
    end
    return ("%s [%d; %s]"):format(text(item.path), item.score, table.concat(reasons, "; "))
  elseif item.title then
    return ("%s — %s"):format(text(item.title), text(item.path))
  end
  return text(item.path)
end

local function natural(value)
  return type(value) == "number" and value >= 1 and value % 1 == 0 and value <= 2147483647
end

function M.rows(kind, result)
  if type(result) ~= "table" or not vim.islist(result.items) or type(result.truncated) ~= "boolean" then
    return nil
  end
  local items = {}
  for _, item in ipairs(result.items) do
    if type(item) ~= "table" then
      return nil
    end
    if kind == "labels" then
      if type(item.tag) ~= "string" or item.tag == "" then
        return nil
      end
      items[#items + 1] = { tag = item.tag }
    else
      if type(item.path) ~= "string" or item.path == "" then
        return nil
      end
      local row = { path = item.path }
      if kind == "documents" then
        if type(item.title) ~= "string" then
          return nil
        end
        row.title = item.title
      elseif kind == "grep" then
        if not natural(item.line) or type(item.text) ~= "string" then
          return nil
        end
        row.line, row.text = item.line, item.text
      elseif kind == "related" then
        if
          not natural(item.score)
          or not vim.islist(item.shared_tags)
          or type(item.incoming) ~= "boolean"
          or type(item.outgoing) ~= "boolean"
        then
          return nil
        end
        for _, tag in ipairs(item.shared_tags) do
          if type(tag) ~= "string" then
            return nil
          end
        end
        row.score, row.shared_tags = item.score, item.shared_tags
        row.incoming, row.outgoing = item.incoming, item.outgoing
      end
      items[#items + 1] = row
    end
  end
  return items
end

return M
