local repo, backend, cli = arg[1], arg[2], arg[3]
vim.opt.runtimepath:prepend(repo)
local igneous = require("igneous")
local api = vim.api
local encoded = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgYGAAAAAEAAH2FzhVAAAAAElFTkSuQmCC"
local f = assert(io.open("test.png", "wb"))
f:write(vim.base64.decode(encoded))
f:close()
vim.fn.writefile({ "![fig](test.png)", "![remote](https://example.org/x.png)", "![escape](../x.png)" }, "note.md")
vim.cmd.edit("note.md")
vim.bo.filetype = "markdown"
local buf = api.nvim_get_current_buf()
local sent, notice = "", nil
rawset(vim, "notify", function(text)
  if text:match("^Igneous:") then
    notice = text
  end
end)
igneous.setup({ backend = backend, cli = cli })
assert(vim.fn.exists(":IgneousImage") == 2, "missing image command")
local function invoke(row, part)
  sent, notice = "", nil
  api.nvim_win_set_cursor(0, { row, 0 })
  vim.cmd.IgneousImage()
  assert(
    vim.wait(5000, function()
      return (sent .. (notice or "")):find(part, 1, true) ~= nil
    end),
    notice or sent
  )
end
vim.env.TERM, vim.env.TMUX, vim.env.IGNEOUS_KITTY_TMUX = "xterm-kitty", nil, nil
invoke(1, "text only")
rawset(api, "nvim_list_uis", function()
  return { { stdout_tty = true, rgb = true } }
end)
rawset(api, "nvim_ui_send", function(bytes)
  sent = sent .. bytes
end)
vim.o.termguicolors = true
invoke(2, "unavailable")
invoke(3, "unavailable")
invoke(1, encoded)
assert(sent:find("U=1", 1, true) and not vim.bo.modifiable and api.nvim_get_current_buf() ~= buf)
api.nvim_exec_autocmds("VimResized", {})
assert(sent:find("a=d,d=I", 1, true) and api.nvim_get_current_buf() == buf)
local other = api.nvim_create_namespace("test.other")
for _, foreign in ipairs({ false, true }) do
  invoke(1, encoded)
  local win = api.nvim_get_current_win()
  local owned = api.nvim_get_hl_ns({ winid = win })
  if foreign then
    api.nvim_win_set_hl_ns(win, other)
  end
  -- Neovim 0.10 may install its own namespace after BufWinLeave.
  -- Observe plugin cleanup before Neovim processes the incoming buffer.
  local leaving
  api.nvim_create_autocmd("BufWinLeave", {
    buffer = 0,
    once = true,
    callback = function()
      leaving = api.nvim_get_hl_ns({ winid = win })
    end,
  })
  api.nvim_win_set_buf(win, buf)
  assert(sent:find("a=d,d=I", 1, true), "buffer replacement leaked the Kitty image")
  local restored = api.nvim_get_hl_ns({ winid = win })
  assert(
    restored ~= owned and leaving ~= owned and (not foreign or leaving == other),
    "incorrect namespace after replacement"
  )
  api.nvim_win_close(win, true)
end
invoke(1, encoded)
api.nvim_buf_delete(0, {})
assert(sent:find("a=d,d=I", 1, true) and api.nvim_get_current_buf() == buf)
vim.env.TMUX = "fake"
invoke(1, "text only")
vim.env.IGNEOUS_KITTY_TMUX = "1"
invoke(1, "\027Ptmux;\027\027_G")
igneous.teardown()
assert(sent:find("a=d,d=I", 1, true) and api.nvim_get_current_buf() == buf and not vim.bo.modified)
