local api = vim.api
local M = {}
local views = {}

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
    destroy(buf, win)
  end
end

return M
