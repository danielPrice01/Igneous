local api = vim.api
local M = {}
local views = {}
local label_namespace = api.nvim_create_namespace("igneous.graph.labels")
local palette = { "Identifier", "String", "Type", "Constant", "Special", "Function", "Statement", "PreProc" }

local function label_group(label)
  local hash = 0
  for index = 1, #label do
    hash = (hash * 31 + label:byte(index)) % 2147483647
  end
  return palette[hash % #palette + 1]
end

function M.options(args, command)
  local mode, raw = "unicode", vim.trim(args)
  if raw ~= "" and raw:sub(1, 1) ~= "{" then
    mode, raw = raw:match("^(%S+)%s*(.*)$")
  end
  if mode ~= "unicode" and mode ~= "ascii" then
    return nil, ("expected :%s [unicode|ascii] [FILTERS_JSON]"):format(command)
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

local function lines(graph, mode, center)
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
  local labels = graph.labels
  if labels == nil then
    labels = {}
  end
  if type(labels) ~= "table" then
    return nil
  end
  for path, label in pairs(labels) do
    if not outgoing[path] or type(label) ~= "string" or label == "" then
      return nil
    end
  end
  local arrow = mode == "ascii" and "->" or "→"
  local title = center and "Igneous local graph" or "Igneous graph"
  local text = { ("%s (%d notes, %d links)"):format(title, #graph.nodes, #graph.edges) }
  local rows, marks, legend = {}, {}, {}
  if center then
    if not outgoing[center] then
      return nil
    end
    text[#text + 1] = "Center: " .. vim.fn.strtrans(center)
    rows[#text] = center
  end
  text[#text + 1] = ""
  local function add_labeled_line(line, label)
    local row = #text
    text[#text + 1] = line
    if label then
      marks[#marks + 1] = { row = row, length = #line, group = label_group(label) }
    end
  end
  if #graph.nodes == 0 then
    text[#text + 1] = "(no notes)"
  end
  for _, path in ipairs(graph.nodes) do
    local label, name = labels[path], vim.fn.strtrans(path)
    if label then
      legend[label] = true
      name = ("%s [%s]"):format(name, vim.fn.strtrans(label))
    end
    add_labeled_line(name, label)
    rows[#text] = path
    local targets = outgoing[path]
    if #targets == 0 then
      text[#text + 1] = "  (no outgoing links)"
    end
    for _, target in ipairs(targets) do
      text[#text + 1] = "  " .. arrow .. " " .. vim.fn.strtrans(target)
      rows[#text] = target
    end
  end
  local primary_labels = vim.tbl_keys(legend)
  table.sort(primary_labels)
  if #primary_labels > 0 then
    text[#text + 1] = ""
    text[#text + 1] = "Label legend:"
    for _, label in ipairs(primary_labels) do
      add_labeled_line("  " .. vim.fn.strtrans(label), label)
    end
  end
  return text, marks, rows
end

--- Open a scratch graph in a split of the calling window.
function M.open(graph, mode, parent, colors, workspace, center)
  local text, marks, rows = lines(graph, mode, center)
  if not text or not marks or not rows then
    return nil, "backend sent invalid graph paths, edges or labels"
  end
  local buf = api.nvim_create_buf(false, true)
  local view = { workspace = workspace, rows = rows }
  views[buf] = view -- Reserve ownership before options or opening can run hooks.
  api.nvim_create_autocmd("BufWipeout", {
    buffer = buf,
    once = true,
    callback = function()
      views[buf] = nil
    end,
  })
  api.nvim_buf_set_lines(buf, 0, -1, false, text)
  if colors then
    for _, mark in ipairs(marks) do
      if vim.fn.hlexists(mark.group) == 1 then
        api.nvim_buf_set_extmark(buf, label_namespace, mark.row, 0, {
          end_col = mark.length,
          hl_group = mark.group,
        })
      end
    end
  end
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
  view.win = win
  return buf
end

function M.selection(buf, row)
  local view = views[buf]
  if view then
    return view.workspace, view.rows[row]
  end
end

function M.teardown()
  for buf, view in pairs(views) do
    views[buf] = nil
    -- A user hook can call teardown while Neovim is already closing the
    -- split. Defer teardown's own window operations until that event ends.
    vim.schedule(function()
      destroy(buf, view.win)
    end)
  end
end

return M
