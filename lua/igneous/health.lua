local M = {}

function M.check()
  local health = vim.health
  health.start("Igneous editor integration")
  if vim.fn.has("nvim-0.10") == 1 then
    health.ok("Neovim 0.10 or newer")
  else
    health.error("Neovim 0.10 or newer is required")
  end

  for _, language in ipairs({ "markdown", "markdown_inline" }) do
    local label = "Markdown parser (" .. language .. ")"
    -- 0.10 returns no value on success and registers filetypes unless given an
    -- empty list. Newer Neovim returns true on success or nil plus an error.
    local ok, loaded, err = pcall(vim.treesitter.language.add, language, { filetype = {} })
    if not ok then
      health.warn(label .. " could not load: " .. tostring(loaded))
    elseif loaded == false or err then
      health.warn(label .. " could not load: " .. (err or "unknown error"))
    else
      health.ok(label .. " loaded")
    end
  end

  local active, enabled, last_error = require("igneous")._status()
  if not active then
    health.info("Editor lifecycle is inactive")
  elseif not enabled then
    health.info("Rendering is disabled by configuration")
  else
    health.ok("Markdown rendering is enabled for configured filetypes")
    if
      not package.loaded["igneous.presentation"]
      and not package.preload["igneous.presentation"]
      and #vim.api.nvim_get_runtime_file("lua/igneous/presentation.lua", false) == 0
    then
      health.warn("Igneous presentation module is missing from runtimepath")
    end
  end
  if last_error then
    health.error("Latest Igneous error: " .. last_error)
  end
end

return M
