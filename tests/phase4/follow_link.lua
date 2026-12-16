local repository, executable = arg[1], arg[2]
vim.opt.runtimepath:prepend(repository)
local api = vim.api
local igneous = require("igneous")
local literal = "target # % $HOME.md"
local links = "風 [heading](target%20%23%20%25%20%24HOME.md#風) [self](#origin)"
vim.fn.writefile({ "# Target", "", "# 風" }, literal)
vim.fn.writefile({
  "\239\187\191# Origin\r",
  "\r",
  links .. "\r",
  "[[leaf]]\r",
  "[bad](../outside.md)\r",
  "[mixed](mixed.md#here)\r",
  "",
}, "source.md", "b")
vim.fn.writefile({ "# Title", "prefix\rsuffix", "# Here", "After" }, "mixed.md")
vim.fn.mkdir("one")
vim.fn.mkdir("two")
vim.fn.writefile({ "# One" }, "one/leaf.md")
vim.fn.writefile({ "# Two" }, "two/leaf.md")
-- Model a different file being opened after validation and before the read.
---@type table
local uv = vim.uv
local fs_read = uv.fs_read
local read_started, checked = false, false
rawset(uv, "fs_read", function(...)
  read_started = true
  return fs_read(...)
end)
require("igneous.file").read("two/leaf.md", uv.fs_lstat("one/leaf.md"), function(bytes)
  checked = bytes == nil
end)
local rejected = vim.wait(1000, function()
  return checked or read_started
end)
rawset(uv, "fs_read", fs_read)
assert(rejected and checked and not read_started, "read a different file before checking its identity")

vim.cmd.edit("source.md")
vim.bo.filetype = "markdown"
local win, source = api.nvim_get_current_win(), api.nvim_get_current_buf()
local original = api.nvim_buf_get_lines(source, 0, -1, true)
vim.keymap.set("n", "gf", "<Nop>", { buffer = source })
igneous.setup({ backend = executable })
assert(vim.fn.exists(":IgneousFollowLink") == 2, "Link navigation command missing")
assert(vim.fn.maparg("gf", "n") == "<Nop>")

local function follow(row, column)
  api.nvim_win_set_cursor(win, { row, column or 0 })
  vim.cmd.IgneousFollowLink()
end

local function expect_error(text)
  assert(
    vim.wait(5000, function()
      local _, _, err = igneous._status()
      return err and err:find(text, 1, true) ~= nil
    end),
    "expected link navigation error: " .. text
  )
  assert(api.nvim_get_current_win() == win and api.nvim_get_current_buf() == source)
end

follow(3, assert(links:find("[heading]", 1, true)) - 1)
assert(
  vim.wait(5000, function()
    return vim.fs.basename(api.nvim_buf_get_name(0)) == literal and api.nvim_win_get_cursor(win)[1] == 3
  end),
  "did not follow the literal filename to the Unicode heading"
)
assert(api.nvim_get_current_win() == win and api.nvim_get_current_line() == "# 風")
local target = api.nvim_get_current_buf()
api.nvim_win_set_buf(win, source)

follow(3, assert(links:find("[self]", 1, true)) - 1)
assert(
  vim.wait(5000, function()
    return api.nvim_win_get_cursor(win)[1] == 1
  end),
  "did not follow the self link"
)
follow(3)
expect_error("no local link")
follow(4)
expect_error("ambiguous note")
follow(5)
expect_error("escapes the workspace")
follow(6)
expect_error("unsupported line endings")

local backend = require("igneous.backend")
local original_follow = backend.follow_link
rawset(backend, "follow_link", function(binary, root, query, done)
  original_follow(binary, root, query, function(result, err)
    rawset(backend, "follow_link", original_follow)
    vim.fn.writefile({ "# Revised", "# 風" }, literal)
    done(result, err)
  end)
end)
follow(3, assert(links:find("[heading]", 1, true)) - 1)
expect_error("target note changed on disk")
vim.fn.writefile({ "# Target", "", "# 風" }, literal)

api.nvim_win_set_buf(win, target)
api.nvim_win_set_cursor(win, { 1, 0 })
api.nvim_win_set_buf(win, source)
api.nvim_create_autocmd("BufEnter", {
  buffer = target,
  once = true,
  callback = igneous.teardown,
})
follow(3, assert(links:find("[heading]", 1, true)) - 1)
assert(
  vim.wait(5000, function()
    return api.nvim_get_current_buf() == target and vim.fn.exists(":IgneousFollowLink") == 0
  end),
  "BufEnter did not tear down Igneous"
)
assert(api.nvim_win_get_cursor(win)[1] == 1, "navigation moved the cursor after teardown")
api.nvim_win_set_buf(win, source)
igneous.setup({ backend = executable })

api.nvim_buf_set_lines(target, 0, 0, false, { "# Unsaved" })
follow(3, assert(links:find("[heading]", 1, true)) - 1)
expect_error("target buffer")
assert(vim.bo[target].modified)

vim.fn.writefile({ "# Externally changed", "", links }, "source.md")
follow(3, assert(links:find("[heading]", 1, true)) - 1)
expect_error("source buffer")
assert(vim.deep_equal(api.nvim_buf_get_lines(source, 0, -1, true), original))

vim.fn.mkdir("another workspace")
vim.cmd.IgneousRefresh("another workspace")
assert(
  vim.wait(5000, function()
    local status = backend.status()
    return status and vim.fs.basename(status.root) == "another workspace"
  end),
  "failed to start the live index in another workspace"
)
follow(3, assert(links:find("[heading]", 1, true)) - 1)
expect_error("live index is watching another workspace")
assert(vim.fs.basename(backend.status().root) == "another workspace")

igneous.teardown()
assert(vim.fn.exists(":IgneousFollowLink") == 0)
assert(vim.fn.maparg("gf", "n") == "<Nop>")
