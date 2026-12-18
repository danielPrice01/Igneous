local repository, executable = arg[1], arg[2]
vim.opt.runtimepath:prepend(repository)
local api = vim.api
---@type table
local uv = vim.uv
local igneous = require("igneous")
local completion = require("igneous.completion")
local context = completion.context
assert(context("[[needle]]", 8).query == "needle")
assert(context("[text](needle#here)", 13).query == "needle")
local anchor = assert(context("[[one.md#partial|label]]", 16))
assert(anchor.target == "one.md" and anchor.query == "partial" and anchor.wiki)
assert(not context("[[needle]]", 5), "must not replace only part of a destination")
assert(not context("\\[[needle", 9), "escaped wiki opener")
assert(not context("![image](needle", 15), "image destination")
vim.fn.writefile({ "# Source" }, "source.md")
vim.fn.writefile({ "---", "title: Needle", "---", "# 風", "", "# 風" }, "target # %.md")
vim.cmd.edit("source.md")
vim.bo.filetype = "markdown"
api.nvim_set_option_value("omnifunc", "ExistingProvider", { buf = 0 })
vim.o.completeopt = "menuone,noselect"
igneous.setup({ backend = executable })
assert(vim.fn.exists(":IgneousCompleteLink") == 2, "Link completion command missing")
assert(vim.fn.maparg("<C-x><C-o>", "i") == "")
vim.keymap.set("i", "<F12>", "<Cmd>IgneousCompleteLink<CR>", { buffer = 0 })

local function input(keys, flags)
  api.nvim_feedkeys(api.nvim_replace_termcodes(keys, true, false, true), flags, false)
end

local function complete(line, label)
  api.nvim_buf_set_lines(0, 0, -1, false, { line })
  local deadline = uv.hrtime() + 3000000000
  local items
  local function receive()
    local info = vim.fn.complete_info({ "items" })
    if #info.items > 0 then
      items = info.items
      input("<C-n><C-y><Esc>", "nt")
    elseif uv.hrtime() >= deadline then
      input("<Esc>", "nt")
    else
      vim.defer_fn(receive, 10)
    end
  end
  vim.defer_fn(receive, 10)
  input("A<F12>", "xt!")
  assert(items and #items == 1, "completion did not return the expected item")
  assert(items[1].abbr == (label or "target # %.md"))
end

complete("[[needle")
assert(api.nvim_get_current_line() == "[[./target%20%23%20%25.md")
complete("風 [label](needle")
assert(api.nvim_get_current_line() == "風 [label](./target%20%23%20%25.md")
complete("[label](./target%20%23%20%25.md#風-1", "風-1")
assert(api.nvim_get_current_line() == "[label](./target%20%23%20%25.md#%E9%A2%A8-1")
complete("[[#sou", "source")
assert(api.nvim_get_current_line() == "[[#source")

local backend = require("igneous.backend")
local request = backend.complete_link
local function ignored(lines, keys, row, column)
  local requested = false
  rawset(backend, "complete_link", function()
    requested = true
    input("<Esc>", "nt")
  end)
  api.nvim_buf_set_lines(0, 0, -1, false, lines)
  assert(not completion.in_markdown(0, row, column), "code parsed as a completion context")
  local deadline = vim.defer_fn(function()
    input("<Esc>", "nt")
  end, 200)
  input(keys, "xt!")
  if not deadline:is_closing() then
    deadline:close()
  end
  rawset(backend, "complete_link", request)
  assert(not requested, "offered link completion inside code")
end

ignored({ "````", "[[needle", "````" }, "2GA<F12>", 1, 0)
ignored({ "`[[needle]]`" }, "0f]i<F12>", 0, 1)

local returned
rawset(backend, "complete_link", function(binary, root, query, done)
  request(binary, root, query, function(result, err)
    rawset(backend, "complete_link", request)
    api.nvim_buf_set_lines(0, 0, -1, false, { "[[changed" })
    done(result, err)
    returned = vim.fn.complete_info({ "items" }).items
    input("<Esc>", "nt")
  end)
end)
api.nvim_buf_set_lines(0, 0, -1, false, { "[[needle" })
local timeout = vim.defer_fn(function()
  input("<Esc>", "nt")
end, 3000)
input("A<F12>", "xt!")
if not timeout:is_closing() then
  timeout:close()
end
assert(returned and #returned == 0 and api.nvim_get_current_line() == "[[changed", "stale completion reached the menu")

local interrupt_items
rawset(backend, "complete_link", function(_, _, _, done)
  rawset(backend, "complete_link", request)
  input("<C-c>A", "nt")
  vim.defer_fn(function()
    assert(api.nvim_get_mode().mode == "i")
    done({ items = { { path = "ignored.md", title = "Ignored", destination = "./ignored.md" } } })
    interrupt_items = vim.fn.complete_info({ "items" }).items
    input("<Esc>", "nt")
  end, 40)
end)
api.nvim_buf_set_lines(0, 0, -1, false, { "[[needle" })
timeout = vim.defer_fn(function()
  input("<Esc>", "nt")
end, 3000)
input("A<F12>", "xt!")
if not timeout:is_closing() then
  timeout:close()
end
assert(
  interrupt_items and #interrupt_items == 0 and api.nvim_get_current_line() == "[[needle",
  "completion survived Ctrl-C and Insert re-entry"
)

local foreign_menu
vim.keymap.set("i", "<F11>", function()
  vim.fn.complete(1, { "existing" })
  vim.cmd.IgneousCompleteLink()
  foreign_menu = vim.fn.complete_info({ "items" }).items
  input("<C-e><Esc>", "nt")
end, { buffer = 0 })
api.nvim_buf_set_lines(0, 0, -1, false, { "[[needle" })
input("A<F11>", "xt!")
assert(foreign_menu and foreign_menu[1].word == "existing", "existing completion menu was replaced")

assert(vim.bo.omnifunc == "ExistingProvider" and vim.o.completeopt == "menuone,noselect")
igneous.teardown()
assert(vim.fn.exists(":IgneousCompleteLink") == 0)
assert(vim.bo.omnifunc == "ExistingProvider")
