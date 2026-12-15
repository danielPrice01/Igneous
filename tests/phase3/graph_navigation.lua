local repository, executable = arg[1], arg[2]
vim.opt.runtimepath:prepend(repository)
local api = vim.api
local igneous = require("igneous")
local literal = "note # % $HOME.md"
vim.fn.writefile({ "# Exact filename" }, literal)
vim.fn.writefile({ "# Removed after drawing" }, "removed.md")
vim.fn.writefile({ "[Target](note%20%23%20%25%20%24HOME.md)" }, "link.md")
vim.cmd.edit({ args = { literal }, magic = { file = false, bar = false } })
local origin = api.nvim_get_current_win()
igneous.setup({ backend = executable, graph_open_on_enter = true })
assert(vim.fn.exists(":IgneousGraphOpen") == 2, "Graph navigation command missing")

local function show_graph(args)
  if args then
    vim.cmd.IgneousGraph(args)
  else
    vim.cmd.IgneousGraph()
  end
  assert(
    vim.wait(5000, function()
      return vim.bo.filetype == "igneous-graph"
    end),
    "Graph did not open"
  )
  return api.nvim_get_current_win(), api.nvim_get_current_buf()
end

local function select_row(text)
  for row, line in ipairs(api.nvim_buf_get_lines(0, 0, -1, false)) do
    if line == text then
      api.nvim_win_set_cursor(0, { row, 0 })
      return row
    end
  end
  error("missing graph row: " .. text)
end

local function expect_error(text)
  assert(
    vim.wait(5000, function()
      local _, _, err = igneous._status()
      return err and err:find(text, 1, true) ~= nil
    end),
    "expected graph navigation error: " .. text
  )
end

local graph_win, graph_buf = show_graph()
local graph_row = select_row(literal)
assert(vim.fn.maparg("<CR>", "n", false, true).buffer == 1)
api.nvim_feedkeys(api.nvim_replace_termcodes("<CR>", true, false, true), "xt", false)
assert(
  vim.wait(5000, function()
    local current = api.nvim_get_current_win()
    return current ~= graph_win and current ~= origin
  end),
  "Enter did not open a note split"
)
assert(vim.fs.basename(api.nvim_buf_get_name(0)) == literal)
assert(api.nvim_get_current_line() == "# Exact filename")
vim.cmd.close()
assert(api.nvim_get_current_win() == graph_win and api.nvim_get_current_buf() == graph_buf)
assert(api.nvim_win_get_cursor(0)[1] == graph_row)

local link_row = select_row("  → " .. literal)
assert(vim.fn.mkdir("another workspace") == 1)
vim.cmd.lcd("another workspace")
vim.cmd.IgneousGraphOpen()
assert(
  vim.wait(5000, function()
    return vim.fs.basename(api.nvim_buf_get_name(0)) == literal and api.nvim_get_current_win() ~= origin
  end),
  "Link row did not open its target in the graph's original workspace"
)
vim.cmd.close()
assert(api.nvim_get_current_win() == graph_win and api.nvim_win_get_cursor(0)[1] == link_row)
vim.cmd.lcd("..")

select_row("removed.md")
assert(vim.fn.delete("removed.md") == 0)
vim.cmd.IgneousGraphOpen()
expect_error("could not resolve the selected note")
assert(api.nvim_get_current_win() == graph_win)
vim.cmd.close()

igneous.setup({ backend = executable })
graph_win = show_graph()
assert(vim.fn.maparg("<CR>", "n") == "", "The default graph installed an Enter mapping")
vim.keymap.set("n", "<CR>", "<Nop>")
assert(vim.fn.maparg("<CR>", "n", false, true).buffer == 0, "Graph hid a mapping added after opening")
vim.cmd.close()
graph_win = show_graph([[{"all":["missing"]}]])
assert(vim.fn.maparg("<CR>", "n", false, true).buffer == 0, "Graph shadowed an existing Enter mapping")
vim.cmd.IgneousGraphOpen()
expect_error("place the cursor on a graph note or link")
assert(api.nvim_get_current_win() == graph_win)
vim.cmd.close()

if vim.fn.has("unix") == 1 then
  local temp = vim.fn.getcwd()
  local root = vim.fs.joinpath(temp, "pinned root")
  local moved = vim.fs.joinpath(temp, "moved root")
  local outside = vim.fs.joinpath(temp, "outside")
  for _, directory in ipairs({ root, outside }) do
    assert(vim.fn.mkdir(directory) == 1)
    vim.fn.writefile({ "# Same path, different workspace" }, vim.fs.joinpath(directory, "target.md"))
  end
  vim.cmd.lcd({ args = { root }, magic = { file = false, bar = false } })
  graph_win = show_graph()
  select_row("target.md")
  assert(vim.fn.rename(root, moved) == 0)
  ---@diagnostic disable-next-line: undefined-field
  assert(vim.uv.fs_symlink(outside, root))
  vim.cmd.IgneousGraphOpen()
  expect_error("could not resolve the selected note in its workspace")
  assert(api.nvim_get_current_win() == graph_win, "Opened a note from a replacement workspace")
  vim.cmd.close()
  vim.cmd.lcd({ args = { temp }, magic = { file = false, bar = false } })

  for _, when in ipairs({ "before-stat", "after-stat" }) do
    local parent = vim.fs.joinpath(moved, when)
    assert(vim.fn.mkdir(parent) == 1)
    local path = vim.fs.joinpath(parent, "target.md")
    vim.fn.writefile({ "# Inside" }, path)
    vim.cmd.lcd({ args = { moved }, magic = { file = false, bar = false } })
    igneous.setup({ backend = executable })
    graph_win = show_graph()
    select_row(when .. "/target.md")
    local uv = vim.uv
    ---@diagnostic disable-next-line: undefined-field
    local lstat = uv.fs_lstat
    local function replace_parent()
      assert(vim.fn.rename(parent, parent .. "-saved") == 0)
      ---@diagnostic disable-next-line: undefined-field
      assert(uv.fs_symlink(outside, parent))
    end
    rawset(uv, "fs_lstat", function(name, callback)
      if name == path and callback then
        if when == "before-stat" then
          replace_parent()
        else
          return lstat(name, function(err, stat)
            vim.schedule(function()
              replace_parent()
              callback(err, stat)
            end)
          end)
        end
      end
      return lstat(name, callback)
    end)
    vim.cmd.IgneousGraphOpen()
    expect_error("the selected note changed during navigation")
    rawset(uv, "fs_lstat", lstat)
    assert(api.nvim_get_current_win() == graph_win, "Opened a note through a replaced directory")
    vim.cmd.close()
  end
end

igneous.teardown()
assert(vim.fn.exists(":IgneousGraphOpen") == 0)
