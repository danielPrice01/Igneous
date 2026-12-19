local api = vim.api
local file = require("igneous.file")
local uv = vim.uv --[[@as table]]
local M = {}
local pending, generation

function M.stop()
  generation = nil
  if pending then
    pcall(pending.kill, pending, 15)
    pending = nil
  end
end

-- Neovim 0.10's vim.ui.open expands filenames. Pass the canonical name
-- literally and allow only the platform's local file association handler.
local function launch(path, report)
  local args = { "xdg-open", path }
  if vim.fn.has("mac") == 1 then
    args = { "/usr/bin/open", path }
  elseif vim.fn.has("win32") == 1 then
    local root = vim.env.SystemRoot
    if not root or not root:match("^%a:[/\\]") or not path:match("^%a:/") then
      report("a local Windows volume is required for the PDF viewer")
      return
    end
    args = { vim.fs.joinpath(root, "System32", "rundll32.exe"), "url.dll,FileProtocolHandler", path }
  end
  local ok = pcall(
    vim.system,
    args,
    { detach = true, stdout = false, stderr = false },
    vim.schedule_wrap(function(result)
      if result.code ~= 0 then
        report("PDF viewer failed")
      end
    end)
  )
  if not ok then
    report("could not launch a PDF viewer")
  end
end

local function association(bytes, relative)
  local ok, result = pcall(vim.json.decode, bytes)
  if not ok or type(result) ~= "table" or result.schema_version ~= 1 or result.ok ~= true then
    return
  end
  local data = result.data
  if type(data) ~= "table" or data.path ~= relative or type(data.metadata) ~= "table" then
    return
  end
  local path = data.metadata.pdf
  if
    type(path) == "string"
    and #path <= 4096
    and not path:find("^[%s/]")
    and not path:find("[:\\%c]")
    and path:lower():match("%.pdf$")
  then
    return path
  end
end

local function inspect(cli, root, relative, current, done, report)
  local args = { cli, "--workspace", root, "--json", "inspect", "--", relative }
  pending = require("igneous.cli_read")(args, 1024 * 1024, function(bytes)
    if not current() then
      return
    end
    pending = nil
    if not bytes then
      report("could not inspect saved note metadata")
      return
    end
    done(association(bytes, relative))
  end)
end

--- Resolve a saved note through the same index and path guards as navigation.
function M.open(options, configured, source_workspace, with_note, report)
  M.stop()
  if not options.backend or not options.cli then
    report("PDF opening requires the backend and CLI")
    return
  end
  local win, buf = api.nvim_get_current_win(), api.nvim_get_current_buf()
  local name, tick = api.nvim_buf_get_name(buf), api.nvim_buf_get_changedtick(buf)
  local bo = vim.bo[buf]
  if name == "" or bo.buftype ~= "" or bo.modified or not vim.tbl_contains(options.filetypes, bo.filetype) then
    report("open a saved Markdown note first")
    return
  end
  local token = {}
  generation = token
  local function current()
    return generation == token
      and configured()
      and api.nvim_get_current_win() == win
      and api.nvim_get_current_buf() == buf
      and api.nvim_buf_get_name(buf) == name
      and api.nvim_buf_get_changedtick(buf) == tick
      and not bo.modified
  end
  source_workspace(options.backend, name, current, function(workspace, relative)
    with_note(workspace, relative, current, function(source, unchanged, stat)
      local function saved()
        if not file.same_file(stat, uv.fs_lstat(source)) then
          report("saved note changed on disk")
          return false
        end
        return unchanged()
      end
      local function open_pdf(path)
        if not saved() then
          return
        end
        if not path then
          report("expected a workspace-relative pdf string in frontmatter")
          return
        end
        local args = { options.cli, "--_editor-pdf-v1", workspace.path, path }
        pending = require("igneous.cli_read")(args, 32, function(permission)
          if not current() or not saved() then
            return
          end
          pending = nil
          if permission ~= "pdf-v1" then
            report("excluded or invalid workspace PDF path")
            return
          end
          with_note(workspace, path, current, function(filename, valid, pdf)
            file.read(
              filename,
              pdf,
              vim.schedule_wrap(function(header)
                if not current() or not saved() or not valid() then
                  return
                end
                if header ~= "%PDF-" or not file.same_file(pdf, uv.fs_lstat(filename)) then
                  report("PDF signature missing or file changed")
                  return
                end
                if vim.fn.has("win32") == 0 and uv.fs_access(filename, "X") then
                  report("refusing to open an executable PDF")
                  return
                end
                launch(filename, report)
              end),
              5
            )
          end)
        end)
      end
      if stat.size > 8 * 1024 * 1024 then
        report("note exceeds the 8 MiB index limit")
        return
      end
      file.read(
        source,
        stat,
        vim.schedule_wrap(function(bytes)
          if not current() or not saved() then
            return
          end
          if not bytes or not require("igneous.navigation").matches(buf, bytes) then
            report("reload the changed note before opening a PDF")
            return
          end
          inspect(options.cli, workspace.path, relative, current, open_pdf, report)
        end)
      )
    end)
  end)
end

return M
