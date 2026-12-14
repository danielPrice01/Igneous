local api = vim.api
local test_file = debug.getinfo(1, "S").source:sub(2)
vim.opt.runtimepath:prepend(vim.fn.fnamemodify(test_file, ":p:h:h:h"))

local own_ns = api.nvim_create_namespace("igneous.presentation.test")
local other_ns = api.nvim_create_namespace("igneous.presentation.test.foreign")
local paint_count = {}
local fail_paint

local function marks(buf, ns)
  return api.nvim_buf_get_extmarks(buf, ns, 0, -1, { details = true })
end

package.preload["igneous.render"] = function()
  return {
    paint = function(buf)
      paint_count[buf] = (paint_count[buf] or 0) + 1
      api.nvim_buf_clear_namespace(buf, own_ns, 0, -1)
      api.nvim_buf_set_extmark(buf, own_ns, 0, 0, {
        virt_text = { { "stub", "Title" } },
        virt_text_pos = "eol",
      })
      if fail_paint == buf then
        error("test failure after partial paint")
      end
    end,
    clear = function(buf)
      api.nvim_buf_clear_namespace(buf, own_ns, 0, -1)
    end,
  }
end

local presentation = require("igneous.presentation")

local function equal(expected, actual, title)
  assert(
    vim.deep_equal(expected, actual),
    ("%s: expected %s, got %s"):format(title, vim.inspect(expected), vim.inspect(actual))
  )
end

local function await(check, title)
  assert(vim.wait(500, check), title)
end

local function drain()
  local done = false
  vim.schedule(function()
    done = true
  end)
  await(function()
    return done
  end, "scheduled callbacks must finish")
end

local function keypress(keys)
  api.nvim_feedkeys(api.nvim_replace_termcodes(keys, true, false, true), "nx", false)
end

local function snapshot(buf)
  return {
    text = api.nvim_buf_get_lines(buf, 0, -1, false),
    tick = api.nvim_buf_get_changedtick(buf),
    modified = vim.bo[buf].modified,
    undo = vim.fn.undotree(),
    mark = api.nvim_buf_get_mark(buf, "a"),
    register = vim.fn.getreginfo("b"),
    macro = vim.fn.getreginfo("q"),
    search = vim.fn.getreginfo("/"),
    foreign = marks(buf, other_ns),
  }
end

local buf = api.nvim_get_current_buf()
api.nvim_buf_set_name(buf, vim.fn.tempname() .. ".md")
api.nvim_buf_set_lines(buf, 0, -1, false, { "# **title**", "first second", "last" })
vim.bo[buf].modified = false
api.nvim_buf_set_mark(buf, "a", 2, 1, {})
api.nvim_buf_set_extmark(buf, other_ns, 0, 2, { end_col = 5, hl_group = "Comment" })
vim.fn.setreg("b", { "register" }, "V")
vim.fn.setreg("q", "w")
vim.fn.setreg("/", "second")
local original = snapshot(buf)

local left = api.nvim_get_current_win()
vim.cmd.vsplit()
local right = api.nvim_get_current_win()
vim.wo[left].conceallevel = 1
vim.wo[left].concealcursor = "c"
vim.wo[right].conceallevel = 3
vim.wo[right].concealcursor = "nv"
local function window_options()
  return {
    { vim.wo[left].conceallevel, vim.wo[left].concealcursor },
    { vim.wo[right].conceallevel, vim.wo[right].concealcursor },
  }
end
local original_options = window_options()
local other = api.nvim_create_buf(true, false)
api.nvim_buf_set_lines(other, 0, -1, false, { "# another" })
local foreign_group = api.nvim_create_augroup("IgneousPresentation", {})
local foreign_autocmd = api.nvim_create_autocmd("User", {
  pattern = "Phase1Foreign",
  group = foreign_group,
  callback = function() end,
})
presentation.attach(0)
presentation.attach(buf)
presentation.attach(other)
await(function()
  return #marks(buf, own_ns) == 1
end, "normal mode paints the shared buffer")
equal(1, paint_count[buf], "two windows and duplicate attach still paint once")
equal(nil, paint_count[other], "hidden buffer is not painted")
equal(original_options, window_options(), "initial paint preserves foreign window options")

local before_transitions = paint_count[buf]
local observed = {}
local watcher = api.nvim_create_autocmd("ModeChanged", {
  callback = function()
    local event = vim.v.event --[[@as { new_mode: string }]]
    local mode = event.new_mode
    observed[mode] = { #marks(buf, own_ns), #marks(other, own_ns) }
  end,
})
keypress("i<Esc>v<Esc>V<Esc><C-v><Esc>R<Esc>gh<Esc>gH<Esc>g<C-h><Esc>d<Esc>:<Esc>i<C-o><Esc><Esc>")
for _, mode in ipairs({ "i", "v", "V", "\22", "R", "s", "S", "\19", "no", "c", "niI" }) do
  equal({ 0, 0 }, observed[mode], "source upon entry to " .. vim.fn.keytrans(mode))
end
await(function()
  return #marks(buf, own_ns) == 1
end, "marks return after rapid changes end in normal mode")
equal(before_transitions + 1, paint_count[buf], "rapid transitions coalesce repaint")
equal(original, snapshot(buf), "mode changes preserve editor data")

equal(false, presentation.toggle(buf), "one toggle disables both splits")
equal(0, #marks(buf, own_ns), "toggle immediately clears the owned marks")
api.nvim_set_current_win(left)
api.nvim_buf_set_name(buf, vim.fn.tempname() .. ".md")
drain()
equal(0, #marks(buf, own_ns), "switching splits and renaming do not reset a buffer toggle")
equal(true, presentation.toggle(0), "toggling the alternate split re-enables the same buffer")
await(function()
  return #marks(buf, own_ns) == 1
end, "toggle re-paints the buffer shown in both splits")

api.nvim_win_set_buf(right, other)
await(function()
  return #marks(other, own_ns) == 1
end, "a newly visible inactive split paints in Normal mode")
observed = {}
keypress("v<Esc>")
equal({ 0, 0 }, observed.v, "Visual mode clears both visible buffers")
await(function()
  return #marks(buf, own_ns) == 1 and #marks(other, own_ns) == 1
end, "independent splits both repaint in Normal mode")
equal(false, presentation.toggle(other), "inactive buffers have independent toggles")
equal(1, #marks(buf, own_ns), "toggling a different buffer leaves the active buffer painted")
equal(0, #marks(other, own_ns), "inactive split clears immediately")
presentation.detach(other)
equal(nil, presentation.toggle(other), "detached buffer cannot be toggled")

local tab = api.nvim_get_current_tabpage()
vim.cmd.tabnew()
drain()
equal(0, #marks(buf, own_ns), "leaving a tab clears its hidden buffers")
api.nvim_set_current_tabpage(tab)
await(function()
  return #marks(buf, own_ns) == 1
end, "returning to a tab repaints its visible buffers")

api.nvim_win_set_cursor(left, { 2, 0 })
keypress("@q")
equal({ 2, 6 }, api.nvim_win_get_cursor(left), "a recorded macro still moves across the source")
keypress("I!<Esc>")
await(function()
  return #marks(buf, own_ns) == 1
end, "painting resumes after a native edit")
equal("!first second", api.nvim_buf_get_lines(buf, 1, 2, false)[1], "native Insert mode edit")
keypress("u")
equal("first second", api.nvim_buf_get_lines(buf, 1, 2, false)[1], "one undo restores edited line")
keypress("<C-r>")
equal("!first second", api.nvim_buf_get_lines(buf, 1, 2, false)[1], "redo restores the native edit")
keypress("u")

vim.wo[left].conceallevel = 2
vim.wo[right].concealcursor = "i"
local changed_options = window_options()
local before_teardown = snapshot(buf)
presentation.attach(other)
presentation.teardown()
presentation.teardown()
drain()
equal(0, #marks(buf, own_ns), "teardown clears painted marks")
equal(0, #marks(other, own_ns), "queued work cannot paint after teardown")
equal(changed_options, window_options(), "teardown preserves changes by other plugins")
equal(before_teardown, snapshot(buf), "teardown preserves editor data")
equal(foreign_autocmd, api.nvim_get_autocmds({ group = foreign_group })[1].id, "foreign augroup survives")
api.nvim_del_autocmd(watcher)

fail_paint = buf
local previous_paints = paint_count[buf]
presentation.attach(buf)
await(function()
  return paint_count[buf] > previous_paints
end, "reattachment starts rendering again")
equal(0, #marks(buf, own_ns), "failed paint clears partial rendering")
fail_paint = nil
presentation.detach(buf)
presentation.attach(buf)
await(function()
  return #marks(buf, own_ns) == 1
end, "reattachment can recover after a failed paint")
api.nvim_win_set_buf(left, other)
drain()
equal(0, #marks(buf, own_ns), "the last visible window leaving clears the buffer")
api.nvim_win_set_buf(left, buf)
await(function()
  return #marks(buf, own_ns) == 1
end, "the buffer repaints when it becomes visible again")
api.nvim_buf_delete(buf, { force = true })
presentation.teardown()
drain()
assert(not api.nvim_buf_is_valid(buf), "wiping an attached buffer is safe")

-- Use the real renderer for a native external reload. Comparing bytes catches
-- CRLF or final-EOL changes that a line-table comparison would hide.
package.preload["igneous.render"] = nil
package.loaded["igneous.render"] = nil
local path = vim.fn.tempname() .. ".md"
local function write_bytes(destination, bytes)
  local file = assert(io.open(destination, "wb"))
  assert(file:write(bytes))
  assert(file:close())
end
local function read_bytes()
  local file = assert(io.open(path, "rb"))
  local bytes = file:read("*a")
  assert(file:close())
  return bytes
end

local source = "# Heading\r\n\r\n- Item"
write_bytes(path, source)
vim.cmd.edit(vim.fn.fnameescape(path))
local note = api.nvim_get_current_buf()
vim.bo[note].autoread = true
local render = require("igneous.render")
local render_ns = api.nvim_get_namespaces()["igneous.render"]
assert(render and render_ns)
presentation.attach(note)
await(function()
  return #marks(note, render_ns) > 0
end, "render the CRLF fixture")
keypress("i<Esc>v<Esc>")
drain()
equal("dos", vim.bo[note].fileformat, "CRLF buffer format is unchanged")
equal(false, vim.bo[note].endofline, "missing final EOL is unchanged")
equal(source, read_bytes(), "display transitions preserve disk bytes")

local replacement = "Plain text\r\n\r\n## New heading"
local uv = vim.uv --[[@as table]]
local stat = assert(uv.fs_stat(path))
local sibling = path .. ".replacement"
write_bytes(sibling, replacement)
assert(uv.fs_utime(sibling, stat.atime.sec, stat.mtime.sec + 2))
assert(uv.fs_rename(sibling, path))
vim.cmd.checktime()
await(function()
  local painted = marks(note, render_ns)
  return #painted == 1 and painted[1][2] == 2 and painted[1][4].hl_group == "@markup.heading.2"
end, "native reload removes obsolete marks and paints the new heading")
equal(
  { "Plain text", "", "## New heading" },
  api.nvim_buf_get_lines(note, 0, -1, false),
  "native reload reads new bytes"
)
presentation.teardown()
drain()
equal(replacement, read_bytes(), "reload and teardown never write the fixture")
assert(vim.fn.delete(path) == 0)

print("A02 presentation checks passed")
