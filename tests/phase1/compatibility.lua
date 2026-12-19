-- G03: isolated stock and synthetic coexistence sessions, with optional screen checks.
local api = vim.api
local source = {
  "# Heading",
  "target **strong** and target",
  "foreign decoration",
  "fold start",
  "fold end",
  "",
  "- Bullet",
  "- Decorated list",
  "",
  "> Decorated quote",
}
local register_text = "A!<Esc>"
local foreign_namespace = api.nvim_create_namespace("phase1-fixture-foreign")
local fixture = {}
local buffer
local windows
local foreign_mark
local conceal_mark
local original_tick
local original_undo

local function equal(expected, actual, context)
  assert(
    vim.deep_equal(expected, actual),
    ("%s: expected %s, got %s"):format(context, vim.inspect(expected), vim.inspect(actual))
  )
end

local function text()
  return api.nvim_buf_get_lines(buffer, 0, -1, false)
end

local function setup()
  -- This fixture checks literal source columns and existing conceal decorations.
  require("igneous").setup({ reading_view = false })
end

function fixture.add_same_cell_decorations()
  api.nvim_buf_set_extmark(buffer, foreign_namespace, 7, 0, {
    virt_text = { { "X", "Comment" } },
    virt_text_pos = "overlay",
    priority = 80,
  })
  api.nvim_buf_set_extmark(buffer, foreign_namespace, 9, 0, {
    end_col = 1,
    conceal = "Y",
    priority = 80,
  })
end

function fixture.prepare(root, path, order)
  vim.opt.runtimepath:prepend(root)
  vim.cmd.colorscheme("habamax")
  if order == "stock" or order == "project-first" then
    setup()
  end

  vim.cmd.edit(vim.fn.fnameescape(path))
  buffer = api.nvim_get_current_buf()
  equal("markdown", vim.bo[buffer].filetype, "stock Markdown detection")
  windows = { api.nvim_get_current_win() }
  original_tick = api.nvim_buf_get_changedtick(buffer)
  original_undo = vim.fn.undotree()
  api.nvim_buf_set_mark(buffer, "a", 2, 0, {})
  vim.fn.setreg("q", api.nvim_replace_termcodes(register_text, true, false, true), "v")
  vim.fn.setreg('"', "untouched", "v")
  vim.cmd.vsplit()
  windows[2] = api.nvim_get_current_win()

  if order == "fixture-first" or order == "project-first" or order == "foreign-baseline" then
    api.nvim_set_option_value("statusline", "fixture status %f", { scope = "global" })
    vim.keymap.set("n", "gl", "`a", { buffer = buffer })
    foreign_mark = api.nvim_buf_set_extmark(buffer, foreign_namespace, 2, 0, {
      virt_text = { { "fixture text", "Comment" } },
      virt_text_pos = "eol",
    })
    conceal_mark = api.nvim_buf_set_extmark(buffer, foreign_namespace, 2, 0, {
      end_col = 7,
      conceal = "?",
    })
    api.nvim_set_option_value("conceallevel", 3, { win = windows[1] })
    api.nvim_set_option_value("concealcursor", "nc", { win = windows[1] })
    api.nvim_set_option_value("conceallevel", 0, { win = windows[2] })
    api.nvim_set_option_value("concealcursor", "", { win = windows[2] })
    api.nvim_set_option_value("foldmethod", "manual", { win = windows[2] })
    api.nvim_win_call(windows[2], function()
      vim.cmd("4,5fold")
    end)
    if order ~= "project-first" then
      fixture.add_same_cell_decorations()
    end
  end

  if order == "fixture-first" then
    setup()
  end
  for _, win in ipairs(windows) do
    api.nvim_win_set_cursor(win, { 1, 0 })
  end
end

function fixture.check_passive()
  equal(source, text(), "source across presentation transitions")
  equal(original_tick, api.nvim_buf_get_changedtick(buffer), "changedtick across presentation transitions")
  equal(original_undo, vim.fn.undotree(), "undo history across presentation transitions")
  equal(false, vim.bo[buffer].modified, "buffer modified state")
  equal({ 2, 0 }, api.nvim_buf_get_mark(buffer, "a"), "user mark")
  equal("untouched", vim.fn.getreg('"'), "unnamed register")
  equal(api.nvim_replace_termcodes(register_text, true, false, true), vim.fn.getreg("q"), "macro register")
end

function fixture.check_foreign()
  equal("fixture status %f", vim.o.statusline, "statusline setting")
  equal("`a", vim.fn.maparg("gl", "n"), "buffer-local mapping")
  local mark = api.nvim_buf_get_extmark_by_id(buffer, foreign_namespace, foreign_mark, { details = true })
  equal({ 2, 0 }, { mark[1], mark[2] }, "foreign extmark position")
  equal({ { "fixture text", "Comment" } }, mark[3].virt_text, "foreign extmark decoration")
  local conceal = api.nvim_buf_get_extmark_by_id(buffer, foreign_namespace, conceal_mark, { details = true })
  equal("?", conceal[3].conceal, "foreign conceal decoration")
  api.nvim_win_call(windows[2], function()
    equal("manual", vim.wo.foldmethod, "window fold method")
    equal(4, vim.fn.foldclosed(4), "foreign manual fold")
  end)
end

function fixture.check_conceal_options()
  equal(3, vim.wo[windows[1]].conceallevel, "first window conceallevel")
  equal("nc", vim.wo[windows[1]].concealcursor, "first window concealcursor")
  equal(0, vim.wo[windows[2]].conceallevel, "second window conceallevel")
  equal("", vim.wo[windows[2]].concealcursor, "second window concealcursor")
end

function fixture.check_editing(use_mapping, ui)
  local jump = use_mapping and "gl" or "`a"
  -- Use a real mapping and native editor actions; keep undo changes separate.
  api.nvim_feedkeys(jump, "xt", false)
  equal({ 2, 0 }, api.nvim_win_get_cursor(0), "jump to source mark")
  vim.fn.setreg("/", "target")
  vim.cmd.normal({ "n", bang = true })
  equal({ 2, 22 }, api.nvim_win_get_cursor(0), "native search reaches the same source column")
  if ui then
    vim.cmd.redraw()
    local pos = vim.fn.screenpos(0, 2, 23)
    equal("t", vim.fn.screenstring(pos.row, pos.col), "display cell for search target")
  end
  vim.cmd.normal({ "@q", bang = true })
  local edited = vim.deepcopy(source)
  edited[2] = edited[2] .. "!"
  equal(edited, text(), "macro edit")
  vim.cmd.undo()
  equal(source, text(), "native undo")
  vim.cmd.redo()
  equal(edited, text(), "native redo")
  vim.cmd.undo()
  equal(source, text(), "source after undoing the edit")
end

function fixture.check_scratch()
  local scratch = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(scratch, 0, -1, false, { "# Scratch" })
  api.nvim_set_option_value("filetype", "markdown", { buf = scratch })
  local win = api.nvim_open_win(scratch, true, {
    relative = "editor",
    row = 1,
    col = 3,
    width = 20,
    height = 2,
  })
  equal(0, vim.wo[win].conceallevel, "scratch window conceallevel")
  vim.cmd.redraw()
  local cell = vim.fn.screenpos(win, 1, 1)
  local scratch_text = vim.fn.screenstring(cell.row, cell.col)
  api.nvim_win_close(win, true)
  return scratch_text
end

function fixture.line_cells(line, width)
  vim.cmd.redraw()
  local result = {}
  for _, win in ipairs(windows) do
    local pos = vim.fn.screenpos(win, line, 1)
    local cells = {}
    for offset = 0, width - 1 do
      cells[offset + 1] = vim.fn.screenstring(pos.row, pos.col + offset)
    end
    result[#result + 1] = table.concat(cells)
  end
  return result
end

function fixture.same_cell_decorations()
  -- Level 2 shows an explicit conceal character; level 3 would suppress it.
  vim.wo[windows[1]].conceallevel = 2
  local cells = { fixture.line_cells(8, 1), fixture.line_cells(10, 1) }
  vim.wo[windows[1]].conceallevel = 3
  return cells
end

function fixture.marker_attrs(line, offset)
  vim.cmd.redraw()
  local attrs = {}
  for _, win in ipairs(windows) do
    local pos = vim.fn.screenpos(win, line or 7, 1)
    attrs[#attrs + 1] = vim.fn.screenattr(pos.row, pos.col + (offset or 0))
  end
  return attrs
end

function fixture.check_inactive_edit()
  local focused = api.nvim_get_current_win()
  local inactive = focused == windows[1] and windows[2] or windows[1]
  local other = api.nvim_create_buf(true, false)
  api.nvim_buf_set_lines(other, 0, -1, false, { "- Bullet" })
  api.nvim_win_set_buf(inactive, other)
  local function cell_at(col)
    vim.cmd.redraw()
    local cell = vim.fn.screenpos(inactive, 1, col)
    return vim.fn.screenstring(cell.row, cell.col), vim.fn.screenattr(cell.row, cell.col)
  end
  local _, source_attr = cell_at(1)
  vim.bo[other].filetype = "markdown"
  vim.treesitter.stop(other)
  assert(
    vim.wait(500, function()
      local char, attr = cell_at(1)
      return char == "-" and attr ~= source_attr
    end),
    "inactive split did not render its list"
  )
  api.nvim_buf_set_text(other, 0, 0, 0, 1, { "x" })
  assert(
    vim.wait(500, function()
      local char, attr = cell_at(1)
      return char == "x" and attr == source_attr and cell_at(2) == " " and cell_at(3) == "B"
    end),
    "API edit in an inactive split left a stale list highlight"
  )
  equal(focused, api.nvim_get_current_win(), "editing an inactive split preserves focus")
  api.nvim_win_set_buf(inactive, buffer)
  api.nvim_buf_delete(other, { force = true })
end

if ... == "rpc-fixture" then
  return fixture
end

local filename = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p")
local root = vim.fs.dirname(vim.fs.dirname(vim.fs.dirname(filename)))

local function run(path, order, ui, baseline_cells, foreign_markers)
  local channel = vim.fn.jobstart({
    vim.v.progpath,
    "--headless",
    "--embed",
    "--clean",
    "-u",
    "NONE",
    "-i",
    "NONE",
    "-n",
    "--noplugin",
    "--cmd",
    "filetype plugin indent on",
  }, { rpc = true })
  assert(channel > 0, "cannot start isolated Neovim child")
  ---@return any result The RPC response type depends on the remote method.
  local function rpc(method, ...)
    return vim.rpcrequest(channel, method, ...)
  end
  local function eval(code, ...)
    return rpc("nvim_exec_lua", code, { ... })
  end
  local function call(method, ...)
    return eval(
      'local name = select(1, ...); return package.loaded["phase1-compatibility"][name](select(2, ...))',
      method,
      ...
    )
  end
  local function input(keys, mode)
    rpc("nvim_input", api.nvim_replace_termcodes(keys, true, false, true))
    assert(
      vim.wait(2000, function()
        return rpc("nvim_get_mode").mode == mode
      end, 10),
      "timed out waiting for mode " .. mode .. " after " .. keys
    )
  end

  local ok, cells = xpcall(function()
    if ui then
      rpc("nvim_ui_attach", 100, 24, {})
    end
    eval(
      [[
      package.loaded["phase1-compatibility"] = assert(loadfile(...))("rpc-fixture")
    ]],
      filename
    )
    call("prepare", root, path, order)
    if order == "project-first" then
      -- Wait for the first paint so these are live additions to a rendered buffer.
      eval([[
        local namespace = vim.api.nvim_create_namespace("igneous.render")
        assert(vim.wait(500, function()
          return #vim.api.nvim_buf_get_extmarks(0, namespace, 0, -1, { limit = 1 }) > 0
        end), "Igneous did not paint before adding foreign decorations")
      ]])
      call("add_same_cell_decorations")
    end
    local project_enabled = order ~= "stock-baseline" and order ~= "foreign-baseline"
    local coexistence = order ~= "stock-baseline" and order ~= "stock"
    local normal_cells
    local normal_attrs, source_attrs
    local marker_cells
    if ui then
      if coexistence then
        marker_cells = call("same_cell_decorations")
        equal(foreign_markers or { { "X", "X" }, { "Y", ">" } }, marker_cells, "visible same-cell decorations")
      end
      if project_enabled then
        -- Check the visible heading band with the native highlighter still active.
        eval("vim.treesitter.start()")
        local heading = call("marker_attrs", 1, 14)
        local body = call("marker_attrs", 2, 32)
        input("i", "i")
        local source_heading = call("marker_attrs", 1, 14)
        equal(body, call("marker_attrs", 2, 32), "heading background stays off the next line")
        for win, attr in ipairs(heading) do
          assert(attr ~= source_heading[win], "heading looks identical in Normal and Insert in split " .. win)
        end
        input("<Esc>", "n")
        equal(heading, call("marker_attrs", 1, 14), "heading restored after Insert")
      end
      -- Recent stock Markdown ftplugins also apply @markup.list.
      eval("vim.treesitter.stop()")
      normal_cells = call("line_cells", 7, 10)
      for win, line in ipairs(normal_cells) do
        assert(line:find("Bullet", 1, true), "list item is not readable in split " .. win)
        equal("-", line:sub(1, 1), "source marker in split " .. win)
      end
      normal_attrs = call("marker_attrs")
      if project_enabled then
        eval("vim.cmd.IgneousToggle()")
        source_attrs = call("marker_attrs")
        eval("vim.cmd.IgneousToggle()")
        for win, attr in ipairs(normal_attrs) do
          assert(attr ~= source_attrs[win], "normal mode did not highlight the list marker in split " .. win)
        end
      end
      if coexistence then
        for win, line in ipairs(call("line_cells", 3, 35)) do
          assert(line:find("fixture text", 1, true), "foreign virtual text hidden in split " .. win)
        end
      end
      equal("#", call("check_scratch"), "Markdown scratch window shows source")
    end
    call("check_passive")
    if coexistence then
      call("check_foreign")
    end
    for _, mode in ipairs({
      { "i", "i" },
      { "v", "v" },
      { "V", "V" },
      { "<C-v>", "\022" },
    }) do
      input(mode[1], mode[2])
      call("check_passive")
      if ui then
        equal(baseline_cells or normal_cells, call("line_cells", 7, 10), "source shown in mode " .. mode[1])
        equal(source_attrs or normal_attrs, call("marker_attrs"), "source marker attribute in mode " .. mode[1])
      end
      input("<Esc>", "n")
      if ui then
        equal(normal_cells, call("line_cells", 7, 10), "Normal display restored after mode " .. mode[1])
        equal(normal_attrs, call("marker_attrs"), "Normal marker attribute restored after mode " .. mode[1])
      end
    end
    if ui and project_enabled then
      call("check_inactive_edit")
    end
    call("check_editing", coexistence, ui)
    eval('vim.cmd.colorscheme("default"); vim.cmd.colorscheme("habamax")')
    if project_enabled then
      eval('require("igneous").teardown()')
    end
    if coexistence then
      call("check_foreign")
      call("check_conceal_options")
    end
    if ui then
      equal(baseline_cells or normal_cells, call("line_cells", 7, 10), "source after teardown in both splits")
      equal(source_attrs or normal_attrs, call("marker_attrs"), "source marker attribute after teardown")
      if coexistence then
        equal(foreign_markers or marker_cells, call("same_cell_decorations"), "same-cell decorations after teardown")
      end
    end
    if ui and order == "stock" then
      local raw = {
        "### ***Heading***",
        "",
        "***test*** _it_ __bold__ ~~gone~~ <u>under</u>",
        "",
        [[A $\alpha + \beta$ and $\infty$.]],
        "",
        "`**literal**`",
        "",
        [[Unknown $\unavailable{x}$]],
        "",
        "[[Bridge]] and [title](note.md)",
        "",
        "| Item | Value |",
        "| ---- | ----- |",
        [[| **longest** | $\alpha$ |]],
        "| short | plain |",
      }
      eval(
        [[
        vim.cmd.only()
        vim.api.nvim_buf_set_lines(0, 0, -1, false, ...)
        vim.api.nvim_win_set_cursor(0, {1, 0})
        vim.wo.conceallevel = 0
        vim.wo.concealcursor = "c"
        vim.treesitter.start()
        require("igneous").setup({render_math=true,render_tables=true})
      ]],
        raw
      )
      local function screen(line)
        return eval(
          [[
          vim.cmd.redraw()
          local row = vim.fn.screenpos(0, ..., 1).row
          local cells = {}
          for col = 1, 80 do cells[col] = vim.fn.screenstring(row, col) end
          return vim.trim(table.concat(cells))
        ]],
          line
        )
      end
      local function reading()
        equal("H3 Heading", screen(1), "cursor line heading")
        equal("test it bold gone under", screen(3), "nested styles and underline")
        equal("A α + β and ∞.", screen(5), "math in place")
        equal("**literal**", screen(7), "literal code contents")
        equal(raw[9], screen(9), "unsupported math remains readable")
        equal("Bridge and title", screen(11), "readable link labels")
        equal("| longest | α     |", screen(15), "table measures the visible cell")
        equal("| short   | plain |", screen(16), "table preserves alignment")
      end
      reading()
      for _, mode in ipairs({ "i", "v", "V" }) do
        input(mode, mode)
        for _, line in ipairs({ 1, 3, 5, 7 }) do
          equal(raw[line], screen(line), "editing source in " .. mode)
        end
        input("<Esc>", "n")
        reading()
      end
      eval("vim.cmd.vsplit()")
      eval("vim.cmd.IgneousToggle()")
      equal(
        { { 0, "c" }, { 0, "c" } },
        eval([[
        local result = {}
        for _, win in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
          result[#result+1] = {vim.wo[win].conceallevel, vim.wo[win].concealcursor}
        end
        return result
      ]]),
        "split options restored"
      )
      eval("vim.cmd.only(); vim.cmd.IgneousToggle()")
      reading()
      eval("vim.treesitter.stop(); vim.cmd.IgneousToggle(); vim.cmd.IgneousToggle()")
      reading()
      eval("vim.cmd.enew({bang=true})")
      equal(0, eval("return vim.wo.conceallevel"), "plain buffer does not inherit reading view")
      eval("vim.cmd.buffer('#')")
      reading()
      eval("vim.wo.conceallevel = 1; require('igneous').setup({reading_view=false})")
      equal(1, eval("return vim.wo.conceallevel"), "retain a later window option change")
      equal(raw[1], screen(1), "highlight-only option")
      equal(raw, eval("return vim.api.nvim_buf_get_lines(0,0,-1,false)"), "reading never edits source")
    end
    return { normal_cells, marker_cells }
  end, debug.traceback)
  pcall(vim.rpcnotify, channel, "nvim_command", "qa!")
  if vim.fn.jobwait({ channel }, 2000)[1] == -1 then
    vim.fn.jobstop(channel)
    vim.fn.jobwait({ channel }, 2000)
  end
  if not ok then
    error(order .. ": " .. cells, 0)
  end
  print("G03 " .. order .. (ui and " (attached UI)" or " (headless)") .. " passed")
  return cells[1], cells[2]
end

local path = vim.fn.tempname() .. " fixture.md"
local ui = vim.tbl_contains(arg or {}, "ui")
local baseline_only = vim.tbl_contains(arg or {}, "baseline")
local ok, failure = xpcall(function()
  equal(0, vim.fn.writefile(source, path), "write temporary Markdown fixture")
  local stock_cells = run(path, "stock-baseline", ui)
  local foreign_cells, foreign_markers = run(path, "foreign-baseline", ui)
  if not baseline_only then
    run(path, "stock", ui, stock_cells)
    run(path, "fixture-first", ui, foreign_cells, foreign_markers)
    run(path, "project-first", ui, foreign_cells, foreign_markers)
  end
  equal(source, vim.fn.readfile(path), "fixture file on disk")
end, debug.traceback)
vim.fn.delete(path)
if not ok then
  error(failure, 0)
end
