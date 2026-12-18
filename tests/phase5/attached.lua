-- Run a fixture in a child with a real screen grid, including on 0.10.
return function(file)
  local channel = vim.fn.jobstart({
    vim.v.progpath,
    "--embed",
    "--clean",
    "-u",
    "NONE",
    "-i",
    "NONE",
    "-n",
  }, { rpc = true, env = { IGNEOUS_ATTACHED_FIXTURE = "1" } })
  assert(channel > 0, "could not start child Neovim")
  local ok, result = pcall(function()
    vim.rpcrequest(channel, "nvim_ui_attach", 100, 28, {})
    return vim.rpcrequest(channel, "nvim_exec_lua", "dofile(...)", { file })
  end)
  pcall(vim.rpcnotify, channel, "nvim_command", "qa!")
  local exit = vim.fn.jobwait({ channel }, 2000)[1]
  if exit == -1 then
    vim.fn.jobstop(channel)
  end
  assert(ok, vim.inspect(result))
  assert(exit == 0, "embedded Neovim failed to quit")
end
