local repo, executable, order = arg[1], arg[2], arg[3]
if order and vim.fn.has("nvim-0.11.7") == 0 then
  print("UNSUPPORTED Telescope picker fixture: pinned revision requires Neovim >= 0.11.7")
  return
end
vim.opt.runtimepath:prepend(repo)
local api = vim.api
local igneous = require("igneous")
local function telescope()
  local pack = assert(vim.env.IGNEOUS_OWNER_PLUGINS)
  vim.opt.runtimepath:prepend(vim.fs.joinpath(pack, "plenary.nvim"))
  vim.opt.runtimepath:prepend(vim.fs.joinpath(pack, "telescope.nvim"))
  vim.cmd.runtime("plugin/telescope.lua")
  local module = require("telescope")
  module.load_extension("igneous")
  return module.extensions.igneous
end
local pickers = order == "owner-first" and telescope() or nil
vim.fn.writefile(
  { "---", "title: Wind", "year: 2020", "tags: [systems/io]", "---", "needle", "[target](target%20%25.md)" },
  "source.md"
)
vim.fn.writefile({ "---", "year: 2024", "tags: [systems]", "---", "[source](source.md)" }, "target %.md")
vim.cmd.edit("source.md")
igneous.setup({ backend = executable })
if order == "igneous-first" then
  pickers = telescope()
end
assert(vim.fn.exists(":IgneousPick") == 2, "picker command missing")
local origin = api.nvim_get_current_buf()
local origin_win = api.nvim_get_current_win()
local seen = {}
rawset(vim.ui, "select", function(items, options, done)
  seen[#seen + 1] = { items = items, first = options.format_item(items[1]) }
  done(items[1], 1)
end)
local function expect_open(command, basename, row)
  vim.cmd(command)
  assert(
    vim.wait(5000, function()
      return api.nvim_get_current_win() ~= origin_win and vim.fs.basename(api.nvim_buf_get_name(0)) == basename
    end),
    command .. " did not open " .. basename
  )
  if row then
    assert(api.nvim_win_get_cursor(0)[1] == row)
  end
  vim.cmd.close()
end
expect_open("IgneousPick documents target", "target %.md")
expect_open("IgneousPick grep needle", "source.md", 6)
expect_open("IgneousPick labels", "target %.md")
expect_open("IgneousPick backlinks", "target %.md")
expect_open("IgneousPick related", "target %.md")
assert(seen[6].first:find("incoming", 1, true))
if pickers then
  local actions = require("telescope.actions")
  local state = require("telescope.actions.state")
  for _, case in ipairs({
    { "documents", "target", "target %.md", 1 },
    { "grep", "needle", "source.md", 1 },
    { "labels", nil, "target %.md", 2 },
    { "backlinks", nil, "target %.md", 1 },
    { "related", nil, "target %.md", 1 },
  }) do
    pickers[case[1]]({ query = case[2], initial_mode = "normal", previewer = false })
    for _ = 1, case[4] do
      assert(
        vim.wait(5000, function()
          return vim.bo.filetype == "TelescopePrompt" and state.get_selected_entry() ~= nil
        end),
        "Telescope did not show picker rows: " .. case[1]
      )
      actions.select_default(api.nvim_get_current_buf())
    end
    assert(
      vim.wait(5000, function()
        return api.nvim_get_current_win() ~= origin_win and vim.fs.basename(api.nvim_buf_get_name(0)) == case[3]
      end),
      "Telescope selected the wrong note: " .. case[1]
    )
    if case[1] == "grep" then
      assert(api.nvim_win_get_cursor(0)[1] == 6)
    end
    vim.cmd.close()
  end
  assert(vim.fn.mkdir(".igneous") == 1 and vim.fn.mkdir("nested") == 1)
  vim.fn.writefile({ "# Wrong workspace path" }, "nested/target %.md")
  local uv = vim.uv --[[@as table]]
  local target = assert(uv.fs_realpath("target %.md"))
  vim.cmd.lcd("nested")
  pickers.backlinks({ initial_mode = "normal", previewer = false })
  assert(vim.wait(5000, function()
    return vim.bo.filetype == "TelescopePrompt" and state.get_selected_entry() ~= nil
  end))
  actions.select_vertical(api.nvim_get_current_buf())
  assert(
    vim.wait(5000, function()
      return api.nvim_get_current_win() ~= origin_win and uv.fs_realpath(api.nvim_buf_get_name(0)) == target
    end),
    "alternate Telescope action bypassed workspace path resolution"
  )
  vim.cmd.close()
  assert(#seen == 6, "Telescope used the native selector")
end
igneous.setup({ backend = executable, picker_sort = { key = "year", descending = true } })
expect_open("IgneousPick documents", "target %.md")
assert(seen[7].items[2].path == "source.md", "metadata sort order diverged in the native picker")
if pickers then
  local state = require("telescope.actions.state")
  pickers.documents({ initial_mode = "normal", previewer = false, default_text = "md" })
  assert(
    vim.wait(5000, function()
      local entry = vim.bo.filetype == "TelescopePrompt" and state.get_selected_entry()
      return entry and entry.value.path == "target %.md"
    end),
    "Telescope reordered filtered metadata results"
  )
  require("telescope.actions").close(api.nvim_get_current_buf())
  pickers.documents({ initial_mode = "normal", previewer = false, default_text = "wi" })
  assert(
    vim.wait(5000, function()
      local entry = vim.bo.filetype == "TelescopePrompt" and state.get_selected_entry()
      return entry and entry.value.path == "source.md"
    end),
    "short Telescope prompt did not filter the metadata-sorted rows"
  )
  require("telescope.actions").close(api.nvim_get_current_buf())
  pickers.documents({ initial_mode = "normal", previewer = false, sort = { key = "year" } })
  assert(
    vim.wait(5000, function()
      local entry = vim.bo.filetype == "TelescopePrompt" and state.get_selected_entry()
      return entry and entry.value.path == "source.md"
    end),
    "Telescope could not override the default metadata sort"
  )
  require("telescope.actions").close(api.nvim_get_current_buf())
end
local selected
rawset(vim.ui, "select", function(items, _, done)
  selected = function()
    done(items[1], 1)
  end
end)
vim.cmd.IgneousPick("documents")
assert(vim.wait(5000, function()
  return selected ~= nil
end))
igneous.teardown()
selected()
assert(api.nvim_get_current_buf() == origin and vim.fn.exists(":IgneousPick") == 0)
