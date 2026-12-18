local M = {}

local function before(row, col, other_row, other_col)
  return row < other_row or (row == other_row and col < other_col)
end

local non_color = { spell = true, nospell = true, conceal = true, none = true }

local function paint_region(buf, namespace, source, root, lang, query, region)
  local first, col, start_byte, last, end_col, end_byte = unpack(region)
  for id, node, metadata in query:iter_captures(root, source, first, last + 1) do
    local name = query.captures[id]
    if name:sub(1, 1) ~= "_" and not non_color[name] then
      local sr, sc, sb, er, ec, eb = unpack(vim.treesitter.get_range(node, source, metadata[id]))
      -- Injections into quotes and lists can have gaps. Do not color the
      -- continuation markers around the actual injected code.
      if sb < end_byte and start_byte < eb then
        if sb < start_byte then
          sr, sc = first, col
        end
        if eb > end_byte then
          er, ec = last, end_col
        end
        if before(sr, sc, er, ec) then
          local priority = tonumber(metadata.priority or (metadata[id] and metadata[id].priority)) or 100
          vim.api.nvim_buf_set_extmark(buf, namespace, sr, sc, {
            end_row = er,
            end_col = ec,
            hl_group = "@" .. name .. "." .. lang,
            -- Accent above Igneous raw-code styling and below native TS.
            priority = math.floor(math.max(91, math.min(99, priority - 5))),
          })
        end
      end
    end
  end
end

---Use fenced-language injections already loaded in the snapshot. Never start
---or stop Neovim's buffer highlighter or inherit query conceal/spell directives.
function M.paint(buf, namespace, parser, source, fenced)
  local queries = {}
  parser:for_each_tree(function(tree, language_tree)
    if language_tree == parser then
      return
    end
    local lang = language_tree:lang()
    for _, region in ipairs(tree:included_ranges(true)) do
      local fence = fenced[region[1]]
      if fence and region[3] >= fence.start_byte and region[6] <= fence.end_byte then
        if queries[lang] == nil then
          local ok, query = pcall(vim.treesitter.query.get, lang, "highlights")
          queries[lang] = ok and query or false
        end
        local query = queries[lang]
        if query then
          paint_region(buf, namespace, source, tree:root(), lang, query, region)
        end
      end
    end
  end)
end

return M
