local api = vim.api
local M = {}
local views = {}

function M.options(args)
  local mode, raw = "unicode", vim.trim(args)
  if raw ~= "" and raw:sub(1, 1) ~= "{" then
    mode, raw = raw:match("^(%S+)%s*(.*)$")
  end
  if mode ~= "unicode" and mode ~= "ascii" then
    return nil, "expected :IgneousGraph [unicode|ascii] [FILTERS_JSON]"
  end
  if raw == "" then
    return mode, vim.empty_dict()
  end
  local ok, filters = pcall(vim.json.decode, raw)
  if not ok or raw:sub(1, 1) ~= "{" or type(filters) ~= "table" then
    return nil, "expected a JSON object with all, any or exclude label arrays"
  end
  for key, labels in pairs(filters) do
    if (key ~= "all" and key ~= "any" and key ~= "exclude") or not vim.islist(labels) then
      return nil, "expected a JSON object with all, any or exclude label arrays"
    end
    for _, label in ipairs(labels) do
      if type(label) ~= "string" or label == "" or vim.trim(label) ~= label then
        return nil, "graph filters require nonempty labels without surrounding whitespace"
      end
    end
  end
  return mode, filters
end

local function destroy(buf, win)
  if win and api.nvim_win_is_valid(win) and api.nvim_win_get_buf(win) == buf then
    pcall(api.nvim_win_close, win, true)
  end
  if api.nvim_buf_is_valid(buf) then
    pcall(api.nvim_buf_delete, buf, { force = true })
  end
end

local function lines(graph, mode)
  local outgoing = {}
  for _, path in ipairs(graph.nodes) do
    if type(path) ~= "string" or path == "" or outgoing[path] then
      return nil
    end
    outgoing[path] = {}
  end
  for _, edge in ipairs(graph.edges) do
    if type(edge) ~= "table" or type(edge.from) ~= "string" or type(edge.to) ~= "string" then
      return nil
    end
    local targets = outgoing[edge.from]
    if not targets or not outgoing[edge.to] then
      return nil
    end
    targets[#targets + 1] = edge.to
  end
  local arrow = mode == "ascii" and "->" or "→"
  local text = { ("Igneous graph (%d notes, %d links)"):format(#graph.nodes, #graph.edges), "" }
  if #graph.nodes == 0 then
    text[#text + 1] = "(no notes)"
  end
  for _, path in ipairs(graph.nodes) do
    text[#text + 1] = vim.fn.strtrans(path)
    local targets = outgoing[path]
    if #targets == 0 then
      text[#text + 1] = "  (no outgoing links)"
    end
    for _, target in ipairs(targets) do
      text[#text + 1] = "  " .. arrow .. " " .. vim.fn.strtrans(target)
    end
  end
  return text
end

--- Open a scratch graph in a split of the calling window.
function M.open(graph, mode, parent)
  local text = lines(graph, mode)
  if not text then
    return nil, "backend sent invalid graph paths or edges"
  end
  local buf = api.nvim_create_buf(false, true)
  views[buf] = false -- Reserve ownership before options or opening can run hooks.
  api.nvim_create_autocmd("BufWipeout", {
    buffer = buf,
    once = true,
    callback = function()
      views[buf] = nil
    end,
  })
  api.nvim_buf_set_lines(buf, 0, -1, false, text)
  local scope = { buf = buf }
  api.nvim_set_option_value("bufhidden", "wipe", scope)
  api.nvim_set_option_value("modifiable", false, scope)
  api.nvim_set_option_value("readonly", true, scope)
  api.nvim_set_option_value("filetype", "igneous-graph", scope)
  if views[buf] == nil then
    destroy(buf)
    return
  end
  local ok, win = pcall(api.nvim_open_win, buf, true, { split = "below", win = parent })
  if views[buf] == nil then
    destroy(buf, ok and win)
    return
  end
  if not ok then
    destroy(buf)
    return nil, "could not open graph split"
  end
  views[buf] = win
  return true
end

function M.teardown()
  for buf, win in pairs(views) do
    views[buf] = nil
    -- A user hook can call teardown while Neovim is already closing the
    -- split. Defer teardown's own window operations until that event ends.
    vim.schedule(function()
      destroy(buf, win)
    end)
  end
end

return M
