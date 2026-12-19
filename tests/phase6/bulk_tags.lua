local root = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p:h:h:h")
vim.opt.runtimepath:prepend(root)
local api = vim.api
local igneous = require("igneous")
igneous.setup({ backend = false, cli = assert(arg[1]) })
local dir = vim.fn.tempname()
assert(vim.fn.mkdir(dir) == 1)
local function open(name)
  local path = vim.fs.joinpath(dir, name .. ".md")
  vim.fn.writefile({ "---", "tags: [old]", "---", name }, path)
  vim.cmd.edit({ args = { path } })
  vim.bo.filetype = "markdown"
  return api.nvim_get_current_buf(), path
end
local first, a = open("First")
local second, b = open("Second")
assert(vim.fn.exists(":IgneousBulkTags") == 2, "bulk command missing")
local args = first .. "," .. second .. ' ["new"]'
local message, preview
rawset(vim, "notify", function(m)
  if m:find("^Igneous: ") then
    message = m
  end
end)
local function run(choice, mutate, input)
  message, preview = nil, nil
  rawset(vim.fn, "confirm", function(prompt, buttons, default)
    assert(default == 1 and buttons:find("Cancel"))
    preview = prompt
    if mutate then
      mutate()
    end
    return choice
  end)
  vim.cmd("IgneousBulkTags " .. (input or args))
  assert(
    vim.wait(5000, function()
      return message ~= nil
    end),
    "timeout waiting for bulk edit"
  )
  return message
end
local function tags(buf)
  return api.nvim_buf_get_lines(buf, 1, 2, true)[1]
end
assert(run(1):find("cancel"))
assert(preview:find("First.md") and preview:find("Second.md") and preview:find("old") and preview:find("new"))
assert(tags(first) == "tags: [old]" and tags(second) == "tags: [old]")
assert(run(2, nil, first .. "," .. first .. " []"):find("distinct") and not preview)
assert(run(2, nil, "99999999 []"):find("loaded") and not preview)
assert(run(2, nil, first .. "," .. second .. " ["):find("array") and not preview)
assert(run(2, function()
  vim.fn.writefile({ "external" }, b)
end):find("changed"))
assert(tags(first) == "tags: [old]" and tags(second) == "tags: [old]")
vim.fn.writefile({ "---", "tags: [old]", "---", "Second" }, b)
vim.cmd("edit!")
assert(run(2, function()
  vim.bo[second].readonly = true
end):find("changed"))
vim.bo[second].readonly = false
local edit = api.nvim_buf_set_text
rawset(api, "nvim_buf_set_text", function(buf, ...)
  if buf == second then
    error("simulated failure")
  end
  return edit(buf, ...)
end)
assert(run(2):find("1 applied"), message)
rawset(api, "nvim_buf_set_text", edit)
assert(tags(first) == 'tags: ["new"]' and tags(second) == "tags: [old]")
api.nvim_buf_call(first, vim.cmd.undo)
assert(run(2):find("2 applied"), message)
assert(tags(first) == 'tags: ["new"]' and tags(second) == 'tags: ["new"]')
assert(vim.fn.readfile(a)[2] == "tags: [old]" and vim.fn.readfile(b)[2] == "tags: [old]")
for _, buf in ipairs({ first, second }) do
  api.nvim_buf_call(buf, vim.cmd.undo)
  assert(tags(buf) == "tags: [old]")
end
igneous.teardown()
assert(vim.fn.exists(":IgneousBulkTags") == 0)
print("B11 bulk tag checks passed")
