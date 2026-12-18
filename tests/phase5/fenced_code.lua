local api = vim.api
local file = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p")
if not vim.env.IGNEOUS_ATTACHED_FIXTURE then
  dofile(vim.fs.joinpath(vim.fs.dirname(file), "attached.lua"))(file)
  print("A05 fenced code checks passed (attached UI)")
  return
end
vim.opt.runtimepath:prepend(vim.fn.fnamemodify(file, ":p:h:h:h"))
vim.cmd.colorscheme("habamax")

local igneous = require("igneous")
local buf = api.nvim_get_current_buf()
vim.bo[buf].filetype = "markdown"
-- Some runtimes already start Tree-sitter from the Markdown ftplugin.
vim.treesitter.stop(buf)
local lines = {
  "# Heading",
  "",
  "```lua",
  "local value = 42",
  "```",
  "",
  "~~~no_such_igneous_fixture_language",
  "local missing = 17",
  "~~~",
  "",
  "> ~~~lua",
  "> local nested = 13",
  "> ~~~",
  "",
  "<script>const outside = true;</script>",
  "",
  "~~~lua",
  "local unfinished = 23",
}
api.nvim_buf_set_lines(buf, 0, -1, false, lines)
vim.bo[buf].modified = false
local tick, undo = api.nvim_buf_get_changedtick(buf), vim.fn.undotree()

local function marks_at(line)
  local ns = api.nvim_get_namespaces()["igneous.render"]
  return ns and api.nvim_buf_get_extmarks(buf, ns, { line - 1, 0 }, { line - 1, -1 }, { details = true }) or {}
end

local function language_color(line, group)
  for _, mark in ipairs(marks_at(line)) do
    local hl = mark[4].hl_group
    if type(hl) == "string" and hl:match("%.lua$") and (not group or hl == group) then
      return mark
    end
  end
end

local function drain()
  local ready = false
  vim.schedule(function()
    ready = true
  end)
  assert(vim.wait(500, function()
    return ready
  end))
  vim.cmd.redraw()
end

local function number_color()
  local pos = vim.fn.screenpos(0, 4, 15)
  assert(vim.fn.screenstring(pos.row, pos.col) == "4", "number is visible in the fixture grid")
  return vim.fn.screenattr(pos.row, pos.col)
end

api.nvim_set_hl(0, "@number.lua", { fg = "#e06c75", bold = true })
igneous.setup()
drain()
assert(not language_color(4), "Igneous fenced-code highlighting is opt-in")
local raw_color = number_color()
igneous.setup({ render_code = true })
drain()
local number = assert(language_color(4, "@number.lua"), "fallback should use the bundled Lua highlight query")
assert(number[3] == 14 and number[4].end_col == 16 and number[4].priority < 100)
assert(number_color() ~= raw_color, "fallback draws the injected language's color")
assert(language_color(12, "@number.lua")[3] == 17, "nested fenced code excludes quote markers")
assert(not language_color(8), "missing grammar falls back to plain code styling")
assert(not language_color(18), "unclosed fences fall back to plain code styling")
assert(#marks_at(15) == 0, "unrelated language injections must not receive Igneous code styles")

local query_get = vim.treesitter.query.get
rawset(vim.treesitter.query, "get", function(lang, kind)
  if lang == "lua" and kind == "highlights" then
    return nil
  end
  return query_get(lang, kind)
end)
vim.cmd.IgneousToggle()
vim.cmd.IgneousToggle()
drain()
rawset(vim.treesitter.query, "get", query_get)
assert(not language_color(4) and number_color() == raw_color, "missing highlight query falls back to raw style")

vim.treesitter.start(buf, "markdown")
local native = assert(vim.treesitter.get_parser(buf))
native:parse(true)
local function native_number()
  for _, capture in ipairs(vim.treesitter.get_captures_at_pos(buf, 3, 14)) do
    if capture.lang == "lua" and capture.capture == "number" then
      return true
    end
  end
  return false
end
assert(native_number(), "fixture must start actual injected Neovim highlighting")
local foreign = api.nvim_create_namespace("phase5.code.foreign")
local foreign_id = api.nvim_buf_set_extmark(buf, foreign, 3, 0, { hl_group = "Title", end_col = 5 })
vim.cmd.IgneousToggle()
assert(not language_color(4) and native_number(), "buffer toggle leaves native highlighting active")
vim.cmd.IgneousToggle()
drain()
assert(not language_color(4) and native_number() and vim.treesitter.get_parser(buf) == native)
vim.treesitter.stop(buf)
vim.cmd.redraw()
assert(
  vim.wait(500, function()
    return language_color(4) ~= nil
  end),
  "fallback resumes if the native highlighter stops"
)
vim.treesitter.start(buf, "markdown")
native:parse(true)
vim.cmd.redraw()
assert(not language_color(4) and native_number(), "native highlighting takes over on redraw")
igneous.setup({ render_code = false })
drain()
assert(not language_color(4) and native_number(), "disabling the fallback preserves native highlighting")
igneous.setup({ render_code = true })
drain()
assert(not language_color(4) and native_number())
igneous.teardown()
assert(not language_color(4) and native_number() and vim.treesitter.get_parser(buf) == native)
assert(#api.nvim_buf_get_extmark_by_id(buf, foreign, foreign_id, {}) > 0)
assert(api.nvim_buf_get_changedtick(buf) == tick and not vim.bo[buf].modified)
assert(vim.deep_equal(vim.fn.undotree(), undo))
assert(vim.deep_equal(api.nvim_buf_get_lines(buf, 0, -1, false), lines))
