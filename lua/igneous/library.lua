-- Private per-workspace bookmarks and named live collections. All filtering
-- goes through the public list command, never through an Ex or shell string.
local M = {}
local uv = vim.uv --[[@as table]]
local limit = 256 * 1024
local running

function M.stop()
  if running then
    pcall(running.kill, running, 15)
    running = nil
  end
end

local function strings(values)
  if type(values) ~= "table" or not vim.islist(values) then
    return false
  end
  for _, value in ipairs(values) do
    if type(value) ~= "string" or value == "" or value:find("%z") then
      return false
    end
  end
  return true
end

local function load_state(file, root)
  local info, _, code = uv.fs_lstat(file)
  if not info and code == "ENOENT" then
    return { version = 1, root = root, bookmarks = {}, collections = vim.empty_dict() }
  end
  if not info or info.type ~= "file" or info.size > limit then
    return
  end
  local fd = uv.fs_open(file, require("igneous.file").read_flags(), 0)
  if not fd then
    return
  end
  local data = uv.fs_read(fd, limit + 1, 0)
  uv.fs_close(fd)
  if not data or #data ~= info.size then
    return
  end
  local ok, state = pcall(vim.json.decode, data)
  if
    not ok
    or type(state) ~= "table"
    or state.version ~= 1
    or state.root ~= root
    or not strings(state.bookmarks)
    or type(state.collections) ~= "table"
    or vim.islist(state.collections)
  then
    return
  end
  for name, args in pairs(state.collections) do
    if type(name) ~= "string" or not strings(args) then
      return
    end
  end
  return state, data
end

-- The exclusive temporary file doubles as a writer lock. Never replace a
-- stale snapshot or follow a state-file symlink.
local function store(file, state, previous)
  if not next(state.collections) then
    state.collections = vim.empty_dict()
  end
  local encoded = vim.json.encode(state)
  if #encoded > limit then
    return false
  end
  local dir = vim.fs.dirname(file)
  if not pcall(vim.fn.mkdir, dir, "p", 448) then
    return false
  end
  local stat = uv.fs_lstat(dir)
  if not stat or stat.type ~= "directory" then
    return false
  end
  local tmp = file .. ".lock"
  local fd = uv.fs_open(tmp, "wx", 384)
  if not fd then
    return false
  end
  local written = uv.fs_write(fd, encoded, 0)
  local closed = uv.fs_close(fd)
  local current, data = load_state(file, state.root)
  if closed and written == #encoded and current and previous == data and uv.fs_rename(tmp, file) then
    return true
  end
  uv.fs_unlink(tmp)
  return false
end

local function query(cli, root, args, done)
  local cmd = { cli, "--workspace", root, "--json", "list" }
  vim.list_extend(cmd, args)
  local output, size = {}, 0
  local ok, job = pcall(
    vim.system,
    cmd,
    {
      timeout = 10000,
      stderr = false,
      stdout = function(err, data)
        if err then
          size = 8 * 1024 * 1024 + 1
        elseif data then
          size = size + #data
          if size <= 8 * 1024 * 1024 then
            output[#output + 1] = data
          end
        end
      end,
    },
    vim.schedule_wrap(function(result)
      local decoded, response = pcall(vim.json.decode, table.concat(output))
      if
        result.code == 0
        and size <= 8 * 1024 * 1024
        and decoded
        and type(response) == "table"
        and response.ok == true
        and response.schema_version == 1
        and type(response.data) == "table"
        and type(response.data.documents) == "table"
      then
        done(require("igneous.picker").rows("documents", { items = response.data.documents, truncated = false }))
      else
        done()
      end
    end)
  )
  if not ok then
    done()
  else
    running = job
  end
end

-- The backend canonicalizes the root. Session buffers can still contain
-- short Windows directory names or aliases. Resolve the bounded history
-- only on request, keeping recency independent of completion order.
local function recent(ctx, done)
  local prefix = ctx.root:gsub("/$", "") .. "/"
  local history = vim.list_slice(ctx.history)
  local paths = {}
  local function visit(path)
    if path then
      path = vim.fs.normalize(path, { expand_env = false })
      if vim.startswith(path, prefix) then
        paths[#paths + 1] = path:sub(#prefix + 1)
      end
    end
  end
  local function next_path(i)
    if not ctx.current() then
      return
    end
    if i > #history then
      for _, path in ipairs(vim.v.oldfiles) do
        visit(path)
      end
      done(paths)
      return
    end
    uv.fs_realpath(
      history[i],
      vim.schedule_wrap(function(_, path)
        visit(path)
        next_path(i + 1)
      end)
    )
  end
  next_path(1)
end

function M.run(ctx, args)
  local action, name = args[1], args[2]
  local root = ctx.root
  local base = vim.fn.resolve(tostring(vim.fn.stdpath("state")))
  base = vim.fs.normalize(base, { expand_env = false })
  local dir = vim.fs.joinpath(base, "igneous")
  local info = uv.fs_lstat(dir)
  local prefix = root:gsub("/$", "") .. "/"
  if vim.startswith(dir .. "/", prefix) or (info and info.type ~= "directory") then
    return ctx.fail("unsafe library state directory")
  end
  local file = vim.fs.joinpath(dir, vim.fn.sha256(root) .. ".json")
  local state, previous = load_state(file, root)
  if not state then
    return ctx.fail("invalid library state")
  end
  local collections = state.collections
  local function save(message)
    if not store(file, state, previous) then
      return ctx.fail("library busy, changed or unwritable")
    end
    vim.notify("Igneous: " .. message)
  end
  local filters = {}
  if action == "open" and not name then
    local names = vim.tbl_keys(collections)
    table.sort(names)
    if #names == 0 then
      return vim.notify("Igneous: empty collections")
    end
    vim.ui.select(names, { prompt = "Igneous collections", format_item = vim.fn.strtrans }, function(choice)
      if ctx.current() and choice and collections[choice] then
        M.run(ctx, { "open", choice })
      end
    end)
    return
  elseif action == "save" and name and #args > 2 then
    if collections[name] then
      return ctx.fail("collection already exists")
    end
    filters = vim.list_slice(args, 3)
  elseif (action == "open" or action == "forget") and #args == 2 then
    if not collections[name] then
      return ctx.fail("unknown collection")
    end
    if action == "forget" then
      collections[name] = nil
      return save("collection removed")
    end
    filters = collections[name]
  elseif #args ~= 1 or not vim.tbl_contains({ "recent", "bookmarks", "add", "remove" }, action) then
    return ctx.fail("use recent, bookmarks, add, remove, save NAME FILTER ..., open [NAME], or forget NAME")
  end
  query(ctx.cli, root, filters, function(rows)
    if not ctx.current() then
      return
    end
    running = nil
    if not rows then
      return ctx.fail("library list failed, check filters and CLI")
    end
    if action == "save" then
      collections[name] = filters
      return save("collection saved")
    end
    local indexed = {}
    for _, row in ipairs(rows) do
      indexed[row.path] = row
    end
    if action == "add" or action == "remove" then
      local path = ctx.path
      if not path or not indexed[path] then
        return ctx.fail("open an indexed note first")
      end
      for i, bookmark in ipairs(state.bookmarks) do
        if bookmark == path then
          if action == "add" then
            return ctx.fail("already bookmarked")
          end
          table.remove(state.bookmarks, i)
          return save("bookmark removed")
        end
      end
      if action == "remove" then
        return ctx.fail("not bookmarked")
      end
      table.insert(state.bookmarks, path)
      return save("bookmark saved")
    end
    local function show(paths)
      if paths then
        rows = {}
        for _, path in ipairs(paths) do
          if indexed[path] then
            rows[#rows + 1] = indexed[path]
            indexed[path] = nil
          end
        end
      end
      if #rows == 0 then
        return vim.notify("Igneous: empty library result")
      end
      vim.ui.select(
        rows,
        { prompt = "Igneous " .. action, format_item = require("igneous.picker").format },
        function(choice)
          if ctx.current() and choice and vim.tbl_contains(rows, choice) then
            ctx.open(choice.path)
          end
        end
      )
    end
    if action == "recent" then
      recent(ctx, show)
    else
      show(action == "bookmarks" and state.bookmarks or nil)
    end
  end)
end

return M
