-- D08 D09 B12: real workspace discovery, filters, scoped user state and native opening.
local repo, backend, cli, feature = arg[1], arg[2], arg[3], arg[4]
vim.opt.runtimepath:prepend(repo)
local api = vim.api
local plugin = require("igneous")
local function start()
  plugin.setup({ backend = backend, cli = cli })
  assert(vim.fn.exists(":IgneousLibrary") == 2, "missing workspace library command")
end
local notice, items, choose
rawset(vim, "notify", function(message)
  notice = message
end)
rawset(vim.ui, "select", function(rows, _, callback)
  items, choose = rows, callback
end)
local function run(command, expect)
  notice, items, choose = nil, nil, nil
  vim.cmd("IgneousLibrary " .. command)
  assert(
    vim.wait(5000, function()
      return notice ~= nil or items ~= nil
    end),
    command
  )
  if expect then
    assert(notice and notice:find(expect, 1, true), command .. " " .. tostring(notice))
  else
    assert(items and #items > 0, tostring(notice))
  end
end
local function open()
  local win = api.nvim_get_current_win()
  choose(items[1], 1)
  assert(vim.wait(3000, function()
    return api.nvim_get_current_win() ~= win
  end))
  assert(vim.fs.basename(api.nvim_buf_get_name(0)) == "alpha %.md")
  vim.cmd.close()
end
for _, dir in ipairs({ "a", "b" }) do
  vim.fn.mkdir(dir)
  vim.fn.writefile({ "---", "tags: [one]", "year: 2020", "---" }, dir .. "/alpha %.md")
  vim.fn.writefile({ "# beta" }, dir .. "/beta.md")
end
vim.cmd.cd("a")
start()
if not feature or feature == "D08" then
  run("recent", "empty")
  vim.cmd("edit alpha \\%.md")
  vim.cmd.edit("beta.md")
  vim.cmd("edit alpha \\%.md")
  run("recent")
  assert(#items == 2 and items[1].path == "alpha %.md")
  -- A buffer may use a directory alias (including Windows 8.3 names)
  -- while the workspace and index use canonical paths.
  local uv = vim.uv --[[@as table]]
  if uv.fs_symlink(vim.fn.getcwd(), "../alias", { dir = true }) then
    vim.fn.writefile({ "# Added through alias" }, "alias-note.md")
    items, notice = nil, nil
    require("igneous.library").run({
      root = vim.fs.normalize(uv.fs_realpath(".")),
      cli = cli,
      history = { vim.fs.joinpath(vim.fs.dirname(vim.fn.getcwd()), "alias", "alias-note.md") },
      current = function()
        return true
      end,
      fail = error,
    }, { "recent" })
    assert(vim.wait(5000, function()
      return items ~= nil or notice ~= nil
    end))
    assert(items and items[1].path == "alias-note.md", "alias was lost from recent notes")
    vim.fn.delete("alias-note.md")
    vim.cmd("edit alpha \\%.md")
  end
  vim.fn.delete("beta.md")
  run("recent")
  assert(#items == 1)
  vim.cmd.cd("../b")
  run("recent", "empty")
  vim.cmd.cd("../a")
end
if not feature or feature == "D09" then
  vim.cmd("edit alpha \\%.md")
  run("add", "saved")
  run("add", "already")
  plugin.teardown()
  start()
  vim.cmd.cd("../b")
  run("bookmarks", "empty")
  vim.cmd.cd("../a")
  run("bookmarks")
  assert(#items == 1)
  open()
  local note = vim.fn.readfile("alpha %.md")
  assert(vim.fn.rename("alpha %.md", "moved.md") == 0)
  run("bookmarks", "empty")
  assert(vim.fn.rename("moved.md", "alpha %.md") == 0)
  run("remove", "removed")
  assert(vim.deep_equal(note, vim.fn.readfile("alpha %.md")))
  run("bookmarks", "empty")
end
if not feature or feature == "B12" then
  run("save papers --year 2020 --tag-all one", "saved")
  run("save invalid --bad", "failed")
  plugin.teardown()
  start()
  run("open papers")
  assert(#items == 1)
  open()
  vim.cmd.cd("../b")
  run("open papers", "unknown")
  vim.cmd.cd("../a")
  vim.fn.writefile({ "# new" }, "alpha %.md")
  run("open papers", "empty")
  run("forget papers", "removed")
  run("open papers", "unknown")
  -- globpath interprets a search path, including separators and escapes.
  -- Enumerate the literal state directory and check workspace isolation.
  local dir = vim.fs.joinpath(tostring(vim.fn.stdpath("state")), "igneous")
  local files = {}
  for _, name in ipairs(vim.fn.readdir(dir)) do
    if name:match("%.json$") then
      files[#files + 1] = vim.fs.joinpath(dir, name)
    end
  end
  assert(#files == 1, vim.inspect(files))
  vim.fn.writefile({ "locked" }, files[1] .. ".lock")
  run("save busy --year 2024", "busy")
  assert(vim.fn.readfile(files[1] .. ".lock")[1] == "locked")
  vim.fn.writefile({ "broken" }, files[1])
  run("save test --year 2024", "invalid")
  assert(vim.fn.readfile(files[1])[1] == "broken")
end
plugin.teardown()
assert(vim.fn.exists(":IgneousLibrary") == 0)
