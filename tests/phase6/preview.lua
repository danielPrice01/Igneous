local repo, executable = arg[1], arg[2]
vim.opt.runtimepath:prepend(repo)
local api = vim.api
local igneous = require("igneous")
local path = "target %.md"
local lines = { "# 文", "2", "3", "4", "5", "needle", "7", "8", "9", "10", "11" }
local function write()
  vim.fn.writefile(
    vim.tbl_map(function(line)
      return line .. "\r"
    end, lines),
    path
  )
end
write()
vim.fn.writefile({ "origin", "second" }, "source.md")
vim.cmd.edit("source.md")
local origin = api.nvim_get_current_buf()
igneous.setup({ backend = executable })
local notice
rawset(vim, "notify", function(message)
  notice = message
end)
local picks = {}
rawset(vim.ui, "select", function(items, _, done)
  picks[#picks + 1] = function()
    done(items[1], 1)
  end
end)
local function select_result(query)
  local n = #picks
  notice = nil
  vim.cmd("IgneousPick! " .. query)
  assert(
    vim.wait(5000, function()
      return #picks > n
    end),
    notice
  )
  return picks[n + 1]
end
local function expect_preview()
  assert(
    vim.wait(5000, function()
      return api.nvim_get_current_buf() ~= origin
    end),
    notice
  )
  assert(vim.bo.buftype == "nofile" and not vim.bo.buflisted and not vim.bo.modifiable and not vim.bo.modeline)
  return api.nvim_buf_get_lines(0, 0, -1, true)
end
local function rejected(reason)
  assert(
    vim.wait(5000, function()
      return notice and notice:find(reason, 1, true) ~= nil
    end),
    notice
  )
  assert(api.nvim_get_current_buf() == origin)
end
select_result("grep needle")()
assert(vim.deep_equal(expect_preview(), vim.list_slice(lines, 2, 10)))
assert(api.nvim_win_get_cursor(0)[1] == 5)
vim.cmd.close()
assert(api.nvim_get_current_buf() == origin and not vim.bo.modified)
assert(vim.fn.readfile(path)[6] == "needle")
local stale = select_result("grep needle")
lines[6] = "changed"
write()
stale()
rejected("changed")
notice = nil
vim.cmd("IgneousPick! grep absent")
rejected("no matching")
local obsolete = select_result("documents target")
local moved = select_result("documents target")
obsolete()
api.nvim_win_set_cursor(0, { 2, 0 })
moved()
vim.wait(150)
assert(api.nvim_get_current_buf() == origin)
local removed = select_result("documents target")
vim.fn.delete(path)
removed()
rejected("resolve")
lines[2] = ("z"):rep(256 * 1024)
write()
select_result("documents target")()
rejected("256 KiB")
lines[2] = ("文"):rep(260)
lines[3] = "vim: set ts=17:"
write()
select_result("documents target")()
local shown = expect_preview()
assert(shown[1] == "# 文" and shown[2] == ("文"):rep(240) .. "…" and vim.bo.tabstop ~= 17)
local scratch = api.nvim_get_current_buf()
notice = nil
vim.cmd("IgneousPick! documents target")
assert(notice and notice:find("return to the source window", 1, true), "nested preview must keep the original split")
assert(api.nvim_get_current_buf() == scratch)
igneous.teardown()
assert(not api.nvim_buf_is_valid(scratch) and api.nvim_get_current_buf() == origin)
