-- Interpret a deliberately small flowchart grammar as text. There is no
-- script, browser, HTML or third-party renderer in the preview path.
local api = vim.api
local markdown = require("igneous.markdown")
local M = {}

local function fence(buf, row)
  local snapshot = markdown.snapshot(buf, false)
  if not snapshot or row < markdown.body_start(snapshot.lines) then
    return
  end
  local query = vim.treesitter.query.parse("markdown", "(fenced_code_block) @block")
  for _, tree in ipairs(snapshot.trees) do
    for _, block in query:iter_captures(tree:root(), snapshot.text, row, row + 1) do
      local parent = block:parent()
      while parent and parent:type() == "section" do
        parent = parent:parent()
      end
      local info = block:named_child(1)
      local last = block:named_child(block:named_child_count() - 1)
      if
        parent
        and parent:type() == "document"
        and info
        and info:type() == "info_string"
        and vim.trim(vim.treesitter.get_node_text(info, snapshot.text)) == "mermaid"
        and last
        and last:type() == "fenced_code_block_delimiter"
      then
        local first, finish = block:start(), last:start()
        if row >= first and row <= finish and finish - first <= 65 then
          return vim.list_slice(snapshot.lines, first + 2, finish)
        end
      end
    end
  end
end

local shapes = { ["["] = "]", ["("] = ")", ["{"] = "}" }
local function node(text, labels)
  local id, tail = text:match("^([A-Za-z_][A-Za-z_0-9]*)(.*)$")
  if not id or #id > 48 then
    return
  end
  local close = shapes[tail:sub(1, 1)]
  if close then
    local stop = tail:find(close, 2, true)
    if not stop or stop == 2 or stop > 50 then
      return
    end
    local label = tail:sub(1, stop)
    if label:sub(2, -2):find("[%c%[%]{}()<>]") or (labels[id] and labels[id] ~= label) then
      return
    end
    labels[id] = label
    tail = tail:sub(stop + 1)
  end
  return id, vim.trim(tail)
end

local function render(lines)
  local direction, count = nil, 0
  local labels, chains = {}, {}
  for _, line in ipairs(lines) do
    local text = vim.trim(line):gsub(";%s*$", "")
    if text ~= "" then
      if not direction then
        direction = text:match("^flowchart%s+(%u%u)$") or text:match("^graph%s+(%u%u)$")
        if not vim.tbl_contains({ "LR", "RL", "TB", "TD", "BT" }, direction) then
          return
        end
      else
        local chain = {}
        while true do
          local id, tail = node(text, labels)
          count = count + 1
          if not id or not tail or count > 64 then
            return
          end
          chain[#chain + 1] = id
          if tail == "" then
            break
          end
          text = tail:match("^%-%->%s*(.+)$")
          if not text then
            return
          end
        end
        chains[#chains + 1] = chain
      end
    end
  end
  if count == 0 then
    return
  end
  local out = {}
  local horizontal = direction == "LR" or direction == "RL"
  local reverse = direction == "RL" or direction == "BT"
  for _, chain in ipairs(chains) do
    local names = {}
    for i, id in ipairs(chain) do
      names[reverse and #chain - i + 1 or i] = labels[id] or ("[" .. id .. "]")
    end
    if horizontal then
      out[#out + 1] = table.concat(names, reverse and " <-- " or " --> ")
    else
      if #out > 0 then
        out[#out + 1] = ""
      end
      local width = 0
      for _, name in ipairs(names) do
        width = math.max(width, vim.fn.strdisplaywidth(name))
      end
      local pad = (" "):rep(math.floor(width / 2))
      for i, name in ipairs(names) do
        if i > 1 then
          out[#out + 1] = pad .. (reverse and "^" or "|")
          out[#out + 1] = pad .. (reverse and "|" or "v")
        end
        out[#out + 1] = (" "):rep(math.floor((width - vim.fn.strdisplaywidth(name)) / 2)) .. name
      end
    end
  end
  return out
end

--- Explicitly preview the closed top-level Mermaid block under the cursor.
function M.open(configured)
  local buf, win = api.nvim_get_current_buf(), api.nvim_get_current_win()
  local tick, row = api.nvim_buf_get_changedtick(buf), api.nvim_win_get_cursor(win)[1]
  local ok, lines = pcall(fence, buf, row - 1)
  local diagram = ok and lines and render(lines)
  if not diagram then
    vim.notify("Igneous: no supported Mermaid flowchart here, showing source")
    return
  end
  require("igneous.preview").split(diagram, 1, function()
    return configured()
      and api.nvim_get_current_win() == win
      and api.nvim_get_current_buf() == buf
      and api.nvim_buf_get_changedtick(buf) == tick
      and api.nvim_win_get_cursor(win)[1] == row
  end, function(reason)
    vim.notify("Igneous: " .. reason)
  end)
end

return M
