-- Neovim 0.10's LuaLS definitions omit the luv filesystem API.
---@type table
local uv = vim.uv
local M = {}

function M.buffer_has_path(buf, canonical)
  if not vim.api.nvim_buf_is_valid(buf) then
    return false
  end
  local name = vim.api.nvim_buf_get_name(buf)
  local resolved = name ~= "" and uv.fs_realpath(name)
  return resolved and vim.fs.normalize(resolved, { expand_env = false }) == canonical
end

function M.same_file(first, current)
  return current
    and current.type == "file"
    and current.dev == first.dev
    and current.ino == first.ino
    and current.size == first.size
    and current.mtime.sec == first.mtime.sec
    and current.mtime.nsec == first.mtime.nsec
    and current.ctime.sec == first.ctime.sec
    and current.ctime.nsec == first.ctime.nsec
end

function M.read_flags()
  local constants = uv.constants
  if constants.O_NONBLOCK then
    return constants.O_RDONLY + constants.O_NONBLOCK + (constants.O_NOFOLLOW or 0)
  end
  return "r"
end

function M.read(name, expected, done, limit)
  -- Nonblocking on Unix in case a regular file is replaced by a pipe.
  uv.fs_open(name, M.read_flags(), 0, function(open_error, fd)
    if open_error or not fd then
      done(nil)
      return
    end
    uv.fs_fstat(fd, function(stat_error, opened)
      if stat_error or not M.same_file(expected, opened) then
        uv.fs_close(fd, function()
          done(nil)
        end)
        return
      end
      uv.fs_read(fd, limit or expected.size + 1, 0, function(read_error, bytes)
        uv.fs_close(fd, function(close_error)
          done(not read_error and not close_error and bytes or nil)
        end)
      end)
    end)
  end)
end

return M
