local source = debug.getinfo(1, "S").source:sub(2)
local root = vim.fs.dirname(vim.fs.dirname(vim.fs.dirname(vim.fn.fnamemodify(source, ":p"))))
vim.opt.runtimepath:prepend(root)

local api = vim.api
local calls = { load = 0, attach = 0, detach = 0, teardown = 0, toggle = 0 }
local attached = {}
local ns = api.nvim_create_namespace("igneous-test-presentation")
local foreign_ns = api.nvim_create_namespace("igneous-test-foreign")
local fail_attach = false
package.preload["igneous.presentation"] = function()
  calls.load = calls.load + 1
  return {
    attach = function(buf)
      assert(not attached[buf], "duplicate presentation attachment")
      calls.attach = calls.attach + 1
      attached[buf] = true
      api.nvim_buf_set_extmark(buf, ns, 0, 0, {})
      if fail_attach then
        error("injected attach failure")
      end
    end,
    detach = function(buf)
      calls.detach = calls.detach + 1
      attached[buf] = nil
      if api.nvim_buf_is_loaded(buf) then
        api.nvim_buf_clear_namespace(buf, ns, 0, -1)
      end
    end,
    toggle = function(buf)
      assert(attached[buf] ~= nil, "toggle called without attachment")
      calls.toggle = calls.toggle + 1
      attached[buf] = not attached[buf]
      return attached[buf]
    end,
    teardown = function()
      calls.teardown = calls.teardown + 1
      assert(not next(attached), "lifecycle left a buffer attached")
    end,
  }
end

local function eq(expected, actual)
  assert(vim.deep_equal(expected, actual), ("expected %s, got %s"):format(vim.inspect(expected), vim.inspect(actual)))
end

local function read_health()
  vim.cmd.checkhealth("igneous")
  local report = table.concat(api.nvim_buf_get_lines(0, 0, -1, false), "\n")
  vim.cmd.bwipeout()
  return report
end

local function health_contains(text)
  local report = read_health()
  assert(report:find(text, 1, true), report)
end

local regressions = {}
local function verify(condition, message)
  if not condition then
    regressions[#regressions + 1] = message
  end
end

local system, jobstart = vim.system, vim.fn.jobstart
rawset(vim, "system", function()
  error("startup created a system process")
end)
rawset(vim.fn, "jobstart", function()
  error("startup created a job")
end)

local startup_buffer = api.nvim_get_current_buf()
api.nvim_set_option_value("filetype", "text", { buf = startup_buffer })
local lifecycle_group = api.nvim_create_augroup("IgneousLifecycle", {})
local lifecycle_foreign = api.nvim_create_autocmd("FileType", {
  group = lifecycle_group,
  callback = function() end,
})
vim.cmd.runtime("plugin/igneous.lua")
eq(2, vim.fn.exists(":IgneousToggle"))
eq(0, calls.load)
local lifecycle_events = api.nvim_get_autocmds({ group = lifecycle_group, event = "FileType" })
verify(
  lifecycle_events[1] and lifecycle_events[1].id == lifecycle_foreign,
  "setup did not preserve the pre-existing IgneousLifecycle group"
)

local invalid_parser = vim.fn.tempname() .. (vim.fn.has("win32") == 1 and ".dll" or ".so")
eq(0, vim.fn.writefile({ "Not a parser library" }, invalid_parser))
local load_language = vim.treesitter.language.add
rawset(vim.treesitter.language, "add", function(language, opts)
  -- Exercise the real loader with a known invalid file, independently of
  -- glob ordering and the path of the bundled runtime on this platform.
  if language == "markdown" then
    opts = vim.tbl_extend("force", opts or {}, { path = invalid_parser })
  end
  return load_language(language, opts)
end)
local report = read_health()
rawset(vim.treesitter.language, "add", load_language)
vim.fn.delete(invalid_parser)
verify(report:find("Markdown parser (markdown) could not load", 1, true) ~= nil, report)
vim.treesitter.language.register("vim", "markdown")
health_contains("Markdown parser (markdown) loaded")
eq("vim", vim.treesitter.language.get_lang("markdown"))
vim.treesitter.language.register("markdown", "markdown")
eq(0, calls.load)
rawset(vim, "system", system)
rawset(vim.fn, "jobstart", jobstart)

local igneous = require("igneous")
local foreign_group = api.nvim_create_augroup("IgneousTestForeign", {})
local foreign_event = api.nvim_create_autocmd("FileType", {
  group = foreign_group,
  callback = function() end,
})
api.nvim_buf_set_lines(startup_buffer, 0, -1, false, { "# Original" })
api.nvim_buf_set_extmark(startup_buffer, foreign_ns, 0, 0, {})
api.nvim_set_option_value("conceallevel", 1, { win = 0 })
api.nvim_buf_set_keymap(startup_buffer, "n", "<F12>", "gg", {})
api.nvim_set_option_value("filetype", "markdown", { buf = startup_buffer })
eq(1, calls.load)
eq(1, calls.attach)
vim.cmd.runtime("plugin/igneous.lua")
api.nvim_exec_autocmds("FileType", { buffer = startup_buffer })
vim.cmd.split()
eq(1, calls.attach)
vim.cmd.close()
vim.cmd.IgneousToggle()
eq(false, attached[startup_buffer])
api.nvim_buf_set_name(startup_buffer, vim.fn.tempname() .. ".md")
eq(false, attached[startup_buffer])
eq(1, calls.attach)
vim.cmd.IgneousToggle()
eq(true, attached[startup_buffer])

for _, invalid in ipairs({
  false,
  { "markdown" },
  { enabled = 1 },
  { filetypes = "markdown" },
  { filetypes = { "markdown", false } },
  { filetypes = { "" } },
  { filetypes = { ["markdown"] = true } },
}) do
  local ok, message = pcall(igneous.setup, invalid)
  eq(false, ok)
  assert(tostring(message):find("igneous", 1, true), tostring(message))
end
eq(true, attached[startup_buffer])
eq(1, calls.attach)
eq(0, calls.detach)

local options = { filetypes = { "pandoc" }, future = { "ignored" } }
igneous.setup(options)
eq({ filetypes = { "pandoc" }, future = { "ignored" } }, options)
eq(nil, attached[startup_buffer])
options.filetypes[1] = "text"
api.nvim_set_option_value("filetype", "pandoc", { buf = startup_buffer })
eq(true, attached[startup_buffer])
igneous.setup({ filetypes = { "pandoc" } })
eq(2, calls.attach)

api.nvim_set_option_value("hidden", true, {})
vim.cmd.enew()
local scratch = api.nvim_get_current_buf()
api.nvim_set_option_value("buftype", "nofile", { buf = scratch })
api.nvim_set_option_value("filetype", "pandoc", { buf = scratch })
eq(nil, attached[scratch])
api.nvim_set_option_value("buftype", "", { buf = scratch })
eq(true, attached[scratch])
api.nvim_set_option_value("buftype", "nofile", { buf = scratch })
eq(nil, attached[scratch])
local toggle_calls = calls.toggle
local notify = vim.notify
rawset(vim, "notify", function() end)
vim.cmd.IgneousToggle()
rawset(vim, "notify", notify)
eq(toggle_calls, calls.toggle)

vim.filetype.add({ extension = { testnote = "pandoc" } })
vim.cmd("filetype on")
local note = vim.fn.tempname() .. ".testnote"
vim.fn.writefile({ "# Unload fixture" }, note)
local hidden = vim.fn.bufadd(note)
vim.fn.bufload(hidden)
eq(true, attached[hidden])
api.nvim_buf_delete(hidden, { unload = true })
eq(nil, attached[hidden])
api.nvim_set_current_buf(hidden)
eq(true, attached[hidden])
api.nvim_buf_delete(hidden, { force = true })
eq(nil, attached[hidden])
vim.fn.delete(note)

local inactive_buffer = api.nvim_create_buf(false, false)
api.nvim_buf_call(inactive_buffer, function()
  vim.cmd("noautocmd setlocal filetype=pandoc")
end)
eq(nil, attached[inactive_buffer])
local inactive_window = api.nvim_open_win(inactive_buffer, false, { split = "right" })
eq(inactive_buffer, api.nvim_win_get_buf(inactive_window))
eq(true, attached[inactive_buffer])
api.nvim_win_close(inactive_window, true)
api.nvim_buf_delete(inactive_buffer, { force = true })
eq(nil, attached[inactive_buffer])

igneous.setup({ enabled = false })
eq(nil, next(attached))
api.nvim_set_option_value("filetype", "markdown", { buf = startup_buffer })
eq(nil, attached[startup_buffer])
api.nvim_set_current_buf(startup_buffer)
igneous.setup({ filetypes = {} })
eq(nil, attached[startup_buffer])
igneous.setup()
eq(true, attached[startup_buffer])

local teardown_calls = calls.teardown
igneous.teardown()
igneous.teardown()
eq(teardown_calls + 1, calls.teardown)
eq(0, vim.fn.exists(":IgneousToggle"))
eq(nil, next(attached))
eq(0, #api.nvim_buf_get_extmarks(startup_buffer, ns, 0, -1, {}))
eq(1, #api.nvim_buf_get_extmarks(startup_buffer, foreign_ns, 0, -1, {}))
eq({ "# Original" }, api.nvim_buf_get_lines(startup_buffer, 0, -1, false))
eq(1, vim.wo.conceallevel)
eq("gg", vim.fn.maparg("<F12>", "n"))
eq(foreign_event, api.nvim_get_autocmds({ group = foreign_group })[1].id)
api.nvim_exec_autocmds("FileType", { buffer = startup_buffer })
eq(nil, next(attached))
health_contains("inactive")

api.nvim_set_current_buf(startup_buffer)
fail_attach = true
igneous.setup()
eq(nil, next(attached))
eq(0, #api.nvim_buf_get_extmarks(startup_buffer, ns, 0, -1, {}))
health_contains("injected attach failure")
fail_attach = false
api.nvim_set_current_buf(startup_buffer)
api.nvim_exec_autocmds("FileType", { buffer = startup_buffer })
eq(true, attached[startup_buffer])
igneous.teardown()

local called = false
api.nvim_create_user_command("IgneousToggle", function()
  called = true
end, {})
eq(false, pcall(igneous.setup))
vim.cmd.IgneousToggle()
eq(true, called)
igneous.teardown()
eq(2, vim.fn.exists(":IgneousToggle"))
api.nvim_del_user_command("IgneousToggle")

igneous.setup({ enabled = false })
vim.cmd.runtime("plugin/igneous.lua")
eq(nil, next(attached))
called = false
api.nvim_create_user_command("IgneousToggle", function()
  called = true
end, { force = true })
igneous.teardown()
vim.cmd.IgneousToggle()
eq(true, called)
api.nvim_del_user_command("IgneousToggle")

local presentation = package.loaded["igneous.presentation"]
package.loaded["igneous.presentation"] = nil
package.preload["igneous.presentation"] = nil
vim.opt.runtimepath:remove(root)
igneous.setup()
eq(nil, next(attached))
igneous.teardown()
vim.opt.runtimepath:prepend(root)

do
  vim.cmd.enew()
  local buf = api.nvim_get_current_buf()
  local lines = { "# Heading with *emphasis*" }
  api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  api.nvim_set_option_value("filetype", "markdown", { buf = buf })
  local render_ns = api.nvim_create_namespace("igneous.render")
  local foreign = api.nvim_buf_set_extmark(buf, foreign_ns, 0, 0, {})

  local get_parser, parse_query = vim.treesitter.get_string_parser, vim.treesitter.query.parse
  local missing, parser_requested, fail_query = true, false, true
  local invalid_node = "igneous_nonexistent_query_node"
  local partial_marks
  rawset(vim.treesitter, "get_string_parser", function(text, lang, opts)
    if lang == "markdown" then
      parser_requested = true
      if missing then
        return nil, "test parser unavailable"
      end
    end
    return get_parser(text, lang, opts)
  end)
  rawset(vim.treesitter.query, "parse", function(lang, query)
    -- Leave Neovim's runtime queries alone so painting reaches the inline renderer.
    if fail_query and lang == "markdown_inline" and query:find("(emphasis) @markup.italic", 1, true) then
      partial_marks = #api.nvim_buf_get_extmarks(buf, render_ns, 0, -1, {})
      query = query .. "\n(" .. invalid_node .. ") @invalid"
    end
    return parse_query(lang, query)
  end)

  igneous.setup()
  assert(
    vim.wait(1000, function()
      return parser_requested
    end),
    "renderer did not attempt to get the Markdown parser"
  )
  eq(0, #api.nvim_buf_get_extmarks(buf, render_ns, 0, -1, {}))
  local _, _, last_error = igneous._status()
  eq(nil, last_error)

  missing = false
  vim.cmd.IgneousToggle()
  vim.cmd.IgneousToggle()
  assert(
    vim.wait(1000, function()
      return partial_marks ~= nil
    end),
    "renderer did not attempt to compile its inline query"
  )
  assert(partial_marks > 0, "query failure did not occur after block painting")
  eq(0, #api.nvim_buf_get_extmarks(buf, render_ns, 0, -1, {}))
  eq({ 0, 0 }, api.nvim_buf_get_extmark_by_id(buf, foreign_ns, foreign, {}))
  eq(lines, api.nvim_buf_get_lines(buf, 0, -1, false))
  local failure_report = read_health()
  verify(
    failure_report:find("Latest Igneous error:", 1, true) and failure_report:find(invalid_node, 1, true),
    failure_report
  )

  fail_query = false
  rawset(vim.treesitter, "get_string_parser", get_parser)
  rawset(vim.treesitter.query, "parse", parse_query)
  api.nvim_set_current_buf(buf)
  vim.cmd.IgneousToggle()
  vim.cmd.IgneousToggle()
  assert(
    vim.wait(1000, function()
      return #api.nvim_buf_get_extmarks(buf, render_ns, 0, -1, {}) > 0
    end),
    "renderer did not recover after the query compiled"
  )
  igneous.teardown()
  api.nvim_buf_delete(buf, { force = true })
end

package.loaded["igneous.presentation"] = presentation

local help = api.nvim_get_runtime_file("doc/igneous.txt", false)[1]
assert(help, "missing Igneous help")
for _, topic in ipairs({ "igneous.txt", "igneous-setup", "igneous-commands", ":IgneousToggle", "igneous-teardown" }) do
  vim.cmd.help(topic)
  eq("help", vim.bo.filetype)
  eq(vim.fs.normalize(help), vim.fs.normalize(api.nvim_buf_get_name(0)))
  vim.cmd.bwipeout()
end

local group_exists, events = pcall(api.nvim_get_autocmds, { group = lifecycle_group })
verify(
  group_exists and #events == 1 and events[1].id == lifecycle_foreign,
  "teardown did not preserve the pre-existing IgneousLifecycle group and autocmd"
)
igneous.setup()
api.nvim_set_current_buf(startup_buffer)
eq(true, attached[startup_buffer])
local removed_unload = false
for _, event in ipairs(api.nvim_get_autocmds({ event = "BufUnload" })) do
  if event.desc == "Detach Igneous presentation on buffer unload" then
    api.nvim_del_autocmd(event.id)
    removed_unload = true
  end
end
verify(removed_unload, "test could not remove the lifecycle's unload autocmd")
api.nvim_del_augroup_by_name("IgneousLifecycle")
local deleted = pcall(igneous.teardown)
verify(deleted, "teardown raised an error after external removal of IgneousLifecycle")
verify(not next(attached), "teardown left presentation attached after external group removal")
verify(vim.fn.exists(":IgneousToggle") == 0, "teardown left its command after external group removal")
verify(
  pcall(api.nvim_exec_autocmds, "FileType", { buffer = startup_buffer }),
  "teardown left a FileType autocmd active"
)
assert(#regressions == 0, table.concat(regressions, "\n"))
