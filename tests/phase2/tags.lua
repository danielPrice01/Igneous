local root = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p:h:h:h")
vim.opt.runtimepath:prepend(root)
-- Empty and BOM-only files have no detected newline style. Set the fixture's
-- default before opening them so setting the local format cannot dirty them.
vim.opt.fileformats = { "unix", "dos" }

local api = vim.api
local executable = assert(arg[1], "pass the built igneous executable")
local tags = require("igneous.tags")
local dir = vim.fn.tempname()
assert(vim.fn.mkdir(dir) == 1)
local path = vim.fs.joinpath(dir, "paper space.md")

local function write(raw, name)
  local file = assert(io.open(name or path, "wb"))
  assert(file:write(raw))
  assert(file:close())
end

local function read()
  local file = assert(io.open(path, "rb"))
  local raw = file:read("*a")
  assert(file:close())
  return raw
end

local function open(raw)
  write(raw)
  vim.cmd.edit({ args = { path }, bang = true })
  vim.bo.fixendofline = false
  return api.nvim_get_current_buf()
end

local function edit(args, expected, reason)
  local called, changed, err
  tags.edit(api.nvim_get_current_buf(), executable, args, function(result, message)
    assert(not called, "tag edit callback called twice")
    called, changed, err = true, result, message
  end)
  assert(
    vim.wait(5000, function()
      return called == true
    end),
    "tag edit did not finish"
  )
  assert(changed == expected, vim.inspect({ expected, changed, err }))
  if reason then
    assert(type(err) == "string" and err:find(reason, 1, true), err)
  else
    assert(err == nil, err)
  end
end

local function during_parser(mutation, expected_error)
  local system = vim.system
  rawset(vim, "system", function(argv, opts, done)
    mutation()
    return system(argv, opts, done)
  end)
  local ok, err = pcall(edit, '["label"]', nil, expected_error)
  rawset(vim, "system", system)
  assert(ok, err)
end

local function test()
  local bom = "\239\187\191"
  local original = bom .. "---\r\ntitle: 'do not change 風'\r\ntags: [old] # explanation\r\n---\r\nBody"
  local buf = open(original)
  local body_mark = api.nvim_buf_set_extmark(buf, api.nvim_create_namespace("other-plugin"), 4, 1, {})
  edit('["風", "systems/io"]', true)
  assert(read() == original, "tag edit wrote to disk")
  assert(vim.bo.modified and vim.bo.bomb and vim.bo.fileformat == "dos" and not vim.bo.endofline)
  assert(api.nvim_buf_get_lines(buf, 2, 3, false)[1] == 'tags: ["風", "systems/io"] # explanation')
  assert(
    vim.deep_equal(
      api.nvim_buf_get_extmark_by_id(buf, api.nvim_get_namespaces()["other-plugin"], body_mark, {}),
      { 4, 1 }
    )
  )
  vim.cmd.undo()
  assert(api.nvim_buf_get_lines(buf, 2, 3, false)[1] == "tags: [old] # explanation")
  assert(not vim.bo.modified, "one undo must restore the entire tag edit")
  vim.cmd.redo()
  vim.cmd.write()
  assert(read() == original:gsub("%[old%]", '["風", "systems/io"]'))
  edit('["風", "systems/io"]', false)
  assert(not vim.bo.modified, "unchanged tags dirtied the buffer")

  buf = open("Body\r\n---\r\nMore\r\n")
  vim.cmd("let &l:undolevels = &l:undolevels")
  api.nvim_buf_set_lines(buf, 0, 1, false, { "Saved prior edit" })
  vim.cmd.write()
  edit('["label"]', true)
  vim.cmd.undo()
  assert(api.nvim_buf_get_lines(buf, 0, 1, false)[1] == "Saved prior edit")
  vim.cmd.undo()
  assert(api.nvim_buf_get_lines(buf, 0, 1, false)[1] == "Body")
  vim.cmd.redo()
  vim.cmd.redo()
  vim.cmd.write()
  assert(read() == '---\r\ntags: ["label"]\r\n---\r\nSaved prior edit\r\n---\r\nMore\r\n')

  open("")
  edit('["first"]', true)
  vim.cmd.write()
  assert(read() == '---\ntags: ["first"]\n---\n', vim.inspect(read()))

  open(bom)
  edit('["first"]', true)
  vim.cmd.write()
  assert(read() == bom .. '---\ntags: ["first"]\n---\n', vim.inspect(read()))

  open("---\ntags:\n- x\n- y\n---\nBody\n")
  edit("[]", true)
  vim.cmd.undo()
  assert(not vim.bo.modified, "a multiline edit must be a single undo")

  open("---\ntags: invalid\n---\nBody\n")
  edit('["new"]', nil, "existing tags must be a list")
  assert(not vim.bo.modified)
  for _, invalid in ipairs({ "{}", "[false]", '["dup","dup"]', '[" space"]', '["tag",]', '["tag"] []' }) do
    edit(invalid, nil, "tags must")
    assert(not vim.bo.modified)
  end

  buf = open("Original\n")
  api.nvim_buf_set_lines(buf, 0, 1, false, { "Unsaved edit" })
  edit('["label"]', nil, "save or reload")
  assert(api.nvim_buf_get_lines(buf, 0, 1, false)[1] == "Unsaved edit")
  open("Original\n")
  write("On disk!\n")
  edit('["label"]', nil, "changed on disk")
  assert(api.nvim_buf_get_lines(buf, 0, 1, false)[1] == "Original")

  buf = open("Original\n")
  during_parser(function()
    api.nvim_buf_set_lines(buf, 0, 1, false, { "Concurrent edit" })
  end, "buffer changed")
  assert(api.nvim_buf_get_lines(buf, 0, 1, false)[1] == "Concurrent edit")
  assert(read() == "Original\n")

  open("Original\n")
  during_parser(function()
    local replacement = vim.fs.joinpath(dir, "replacement.tmp")
    write("Concurrent file replacement\n", replacement)
    assert(vim.fn.rename(replacement, path) == 0)
  end, "changed on disk")
  assert(not vim.bo.modified and read() == "Concurrent file replacement\n")

  open("Original\n")
  during_parser(function()
    vim.cmd.bwipeout()
  end, "buffer changed")
  assert(read() == "Original\n")

  buf = open("Original\n")
  local called
  tags.edit(buf, executable, '["cancelled"]', function()
    called = true
  end)
  tags.edit(buf, executable, '["duplicate request"]', function(result, err)
    assert(result == nil and type(err) == "string" and err:find("already running", 1, true), err)
  end)
  tags.stop()
  edit('["retry"]', true)
  assert(not called, "cancelled request called back after stop")
  assert(api.nvim_buf_get_lines(buf, 1, 2, false)[1] == 'tags: ["retry"]')

  open("Command entry point\n")
  vim.bo.filetype = "markdown"
  local project = require("igneous")
  project.setup({ cli = executable })
  vim.cmd([=[IgneousTags ["systems/io", "label with spaces"]]=])
  assert(
    vim.wait(5000, function()
      return vim.bo.modified
    end),
    ":IgneousTags did not edit the current buffer"
  )
  assert(api.nvim_buf_get_lines(0, 1, 2, false)[1] == 'tags: ["systems/io", "label with spaces"]')
  assert(read() == "Command entry point\n")
  vim.cmd.undo()
  assert(not vim.bo.modified)

  local saved = "---\ntitle: Paper\ntags: [old]\n---\nOriginal\n"
  open(saved)
  local uv = vim.uv --[[@as table]]
  local seconds = os.time() - 60
  assert(uv.fs_utime(path, seconds, seconds))
  vim.cmd.edit({ args = { path }, bang = true })
  vim.bo.filetype = "markdown"
  edit('["new"]', true)
  assert(api.nvim_buf_get_lines(0, 2, 3, false)[1] == 'tags: ["new"]')
  local rename = vim.fs.joinpath(dir, "same-mtime.tmp")
  local external = saved:gsub("Original", "External")
  write(external, rename)
  assert(uv.fs_utime(rename, seconds, seconds))
  assert(vim.fn.rename(rename, path) == 0)
  for _, bang in ipairs({ false, true }) do
    local written, refusal = pcall(vim.cmd.write, { bang = bang })
    assert(not written and tostring(refusal):find("Igneous: note changed on disk", 1, true), tostring(refusal))
  end
  assert(read() == external and vim.bo.modified)
  vim.cmd.edit({ args = { path }, bang = true })
  edit('["retry after reload"]', true)
  vim.cmd.write()
  assert(read() == external:gsub("%[old%]", '["retry after reload"]'))

  open("Stalled helper\n")
  local system, defer = vim.system, vim.defer_fn
  local fire, killed
  rawset(vim, "system", function()
    return {
      kill = function(_, signal)
        killed = signal
      end,
    }
  end)
  rawset(vim, "defer_fn", function(callback)
    fire = callback
    return {
      is_closing = function()
        return true
      end,
    }
  end)
  local err
  tags.edit(api.nvim_get_current_buf(), executable, '["timed out"]', function(_, failure)
    err = failure
  end)
  assert(vim.wait(5000, function()
    return fire ~= nil
  end))
  fire()
  assert(killed == 9 and err and err:find("timed out", 1, true))
  rawset(vim, "system", system)
  rawset(vim, "defer_fn", defer)
  edit('["retry after timeout"]', true)
  project.teardown()
  assert(vim.fn.exists(":IgneousTags") == 0)
end

local ok, err = xpcall(test, debug.traceback)
vim.fn.delete(dir, "rf")
assert(ok, err)
