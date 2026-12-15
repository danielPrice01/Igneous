-- Representative combined stack. Each load order starts a fresh Neovim.
local api = vim.api
local pack = assert(vim.env.IGNEOUS_OWNER_PLUGINS)
local root = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p:h:h:h")
local order = assert(arg[1], "expected baseline, owner-first or igneous-first")
assert(vim.tbl_contains({ "baseline", "owner-first", "igneous-first" }, order))
vim.opt.runtimepath:prepend(root)
vim.cmd.colorscheme("habamax")
vim.cmd("filetype plugin indent on")

if order == "igneous-first" then
  require("igneous").setup()
end
for _, name in ipairs({
  "plenary.nvim",
  "harpoon",
  "oil.nvim",
  "Comment.nvim",
  "nvim-web-devicons",
  "lualine.nvim",
  "bufferline.nvim",
}) do
  vim.opt.runtimepath:append(pack .. "/" .. name)
end
local oil = require("oil")
oil.setup({ default_file_explorer = false })
require("Comment").setup()
require("nvim-web-devicons").setup()
require("lualine").setup({ options = { theme = "auto", icons_enabled = true } })
require("bufferline").setup()
local data = vim.fn.stdpath("data")
assert(type(data) == "string")
vim.fn.mkdir(data, "p")
local harpoon = require("harpoon")
harpoon:setup()
if order == "owner-first" then
  require("igneous").setup()
end

local function edit(name, lines)
  local path = vim.fs.joinpath(vim.fn.getcwd(), name)
  assert(vim.fn.writefile(lines, path) == 0)
  vim.cmd.edit(vim.fn.fnameescape(path))
  return path, api.nvim_get_current_buf()
end
local note, buffer = edit("Markdown note.md", { "# Title", "", "- Item" })
local statusline, tabline = vim.o.statusline, vim.o.tabline
assert(statusline:find("lualine", 1, true), statusline)
assert(tabline:find("bufferline", 1, true), tabline)
local icon = require("nvim-web-devicons").get_icon("Markdown note.md", "md")
assert(type(icon) == "string" and icon ~= "")

harpoon:list():add()
edit("source.lua", { "local x = 1" })
require("Comment.api").toggle.linewise.current()
assert(api.nvim_get_current_line() == "-- local x = 1")
vim.cmd.undo()
assert(api.nvim_get_current_line() == "local x = 1")
harpoon:list():select(1)
assert(api.nvim_get_current_buf() == buffer and api.nvim_buf_get_name(0) == note)

local loaded = false
oil.open(vim.fn.getcwd(), {}, function()
  loaded = true
end)
assert(
  vim.wait(1000, function()
    return loaded and vim.bo.filetype == "oil" and oil.get_current_dir() ~= nil
  end),
  "Oil failed to open the temporary directory"
)
local function mark_count(buf)
  local ns = api.nvim_get_namespaces()["igneous.render"]
  return ns and #api.nvim_buf_get_extmarks(buf, ns, 0, -1, {}) or 0
end
assert(mark_count(0) == 0, "Oil directory buffers should never be rendered")
harpoon:list():select(1)
assert(api.nvim_get_current_buf() == buffer, "Harpoon did not return to the note from Oil")
if order ~= "baseline" then
  assert(
    vim.wait(1000, function()
      return mark_count(buffer) > 0
    end),
    ("the note must render alongside the owner plugins (mode=%s, filetype=%s, buftype=%s)"):format(
      api.nvim_get_mode().mode,
      vim.bo[buffer].filetype,
      vim.bo[buffer].buftype
    )
  )
end
-- Buffer and window switches can make the owner plugins recompute options.
-- Check ownership after the workflow, then isolate the effect of teardown.
local active_statusline, active_tabline = vim.o.statusline, vim.o.tabline
assert(active_statusline:find("lualine", 1, true), active_statusline)
assert(active_tabline:find("bufferline", 1, true), active_tabline)
if order ~= "baseline" then
  require("igneous").teardown()
end
assert(mark_count(buffer) == 0)
assert(vim.o.statusline == active_statusline, "teardown changed Lualine's active statusline")
assert(vim.o.tabline == active_tabline, "teardown changed Bufferline's active tabline")
assert(vim.deep_equal(vim.fn.readfile(note), { "# Title", "", "- Item" }))
print("G03 representative stack " .. order .. " passed")
