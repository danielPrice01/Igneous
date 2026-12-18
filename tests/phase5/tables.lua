-- A real grid is needed to prove that virtual padding aligns the rendered pipes.
local api = vim.api
local file = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p")
local lines = {
  "| Left | Right | Center |",
  "| :--- | ---: | :---: |",
  [[| a\|b | 界 | x |]],
  "| longer | abcd | xyz | surplus |",
  "| q |",
  "| | z | |",
  "",
  "No lead | Delimiter",
  "--- | ---",
  "a | b",
  "",
  "```markdown",
  "| left | right |",
  "| --- | --- |",
  "| a | b |",
  "```",
  "",
  "| Width | Next |",
  "| --- | --- |",
  "| · | x |",
  "| xx | x |",
}

if vim.env.IGNEOUS_TABLE_TEST_CHILD then
  vim.opt.runtimepath:prepend(vim.fn.fnamemodify(file, ":h:h:h"))
  vim.cmd.colorscheme("habamax")
  local igneous = require("igneous")
  vim.bo.filetype = "markdown"
  api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.bo.modified = false
  local tick = api.nvim_buf_get_changedtick(0)
  local original_conceal = vim.wo.conceallevel
  local foreign = api.nvim_create_namespace("phase5.tables.foreign")
  local foreign_id = api.nvim_buf_set_extmark(0, foreign, 0, 1, { hl_group = "Title", end_col = 5 })

  local function drain()
    local ready = false
    vim.schedule(function()
      ready = true
    end)
    assert(
      vim.wait(5000, function()
        return ready
      end),
      "scheduled rendering did not finish"
    )
    vim.cmd.redraw()
  end

  local function pipes(line)
    local position = vim.fn.screenpos(0, line, 1)
    local columns = {}
    for col = 1, vim.o.columns do
      if vim.fn.screenstring(position.row, col) == "|" then
        columns[#columns + 1] = col
      end
    end
    return columns
  end

  local function mark_rows()
    local render = api.nvim_get_namespaces()["igneous.render"]
    local rows = {}
    for _, mark in ipairs(render and api.nvim_buf_get_extmarks(0, render, 0, -1, { details = true }) or {}) do
      if mark[4].virt_text_pos == "inline" then
        rows[mark[2] + 1] = true
      end
    end
    return rows
  end

  package.loaded["phase5-tables"] = function()
    vim.cmd("set ambiwidth=single")
    igneous.setup()
    drain()
    local source_pipes = pipes(1)
    assert(not next(mark_rows()), "table layout is opt-in")
    igneous.setup({ render_tables = true })
    drain()
    local header = pipes(1)
    assert(#header == 4 and not vim.deep_equal(source_pipes, header), "real grid should show visual padding")
    assert(vim.deep_equal(header, pipes(2)), "separator row aligns with header")
    local unicode = pipes(3)
    assert(#unicode == 5, "escaped pipe remains part of the source cell")
    table.remove(unicode, 2)
    assert(vim.deep_equal(header, unicode), "escaped pipe and wide glyph do not skew alignment")
    assert(vim.deep_equal(header, { unpack(pipes(4), 1, 4) }), "surplus cells stay after the aligned columns")
    assert(vim.deep_equal({ header[1], header[2] }, pipes(5)), "ragged rows align their existing pipes")
    assert(vim.deep_equal(header, pipes(6)), "empty cells align")
    assert(vim.deep_equal(pipes(8), pipes(9)) and vim.deep_equal(pipes(9), pipes(10)), "no outside pipes required")
    assert(not mark_rows()[13] and not mark_rows()[14], "fenced example stays source")
    local function cell(line, text)
      local row = vim.fn.screenpos(0, line, 1).row
      for col = 1, vim.o.columns do
        if vim.fn.screenstring(row, col) == text then
          return col
        end
      end
      error("missing screen cell: " .. text)
    end
    assert(cell(3, "界") + 1 == cell(4, "d"), "right-aligned wide and narrow cells end at the same display column")
    assert(cell(3, "x") == cell(4, "y"), "shorter text is centered in the same column")

    assert(vim.fn.strdisplaywidth("·") == 1 and vim.deep_equal(pipes(20), pipes(21)))
    vim.cmd("set ambiwidth=double")
    drain()
    assert(
      vim.fn.strdisplaywidth("·") == 2 and vim.deep_equal(pipes(20), pipes(21)),
      "ambiwidth change realigns cells"
    )
    vim.cmd("set ambiwidth=single")
    drain()
    assert(
      vim.fn.strdisplaywidth("·") == 1 and vim.deep_equal(pipes(20), pipes(21)),
      "restoring ambiwidth realigns cells"
    )

    local seen = {}
    local watcher = api.nvim_create_autocmd("ModeChanged", {
      callback = function()
        seen[api.nvim_get_mode().mode] = next(mark_rows()) ~= nil
      end,
    })
    api.nvim_feedkeys(api.nvim_replace_termcodes("i<Esc>v<Esc>", true, false, true), "nx", false)
    assert(seen.i == false and seen.v == false, "Insert and Visual clear inline padding immediately")
    api.nvim_del_autocmd(watcher)
    drain()
    assert(vim.deep_equal(header, pipes(1)), "Normal mode resumes alignment")
    vim.cmd.IgneousToggle()
    drain()
    assert(vim.deep_equal(source_pipes, pipes(1)), "buffer toggle shows source columns")
    igneous.setup({ render_math = true, render_tables = true })
    drain()
    assert(not next(mark_rows()), "reconfiguration preserves the disabled buffer toggle")
    vim.cmd.IgneousToggle()
    drain()
    igneous.setup({ render_math = true, render_tables = false })
    drain()
    assert(vim.deep_equal(source_pipes, pipes(1)), "disabling tables retains source columns")
    igneous.teardown()
    assert(api.nvim_buf_get_changedtick(0) == tick and not vim.bo.modified)
    assert(vim.deep_equal(api.nvim_buf_get_lines(0, 0, -1, false), lines))
    assert(vim.wo.conceallevel == original_conceal)
    assert(#api.nvim_buf_get_extmark_by_id(0, foreign, foreign_id, {}) > 0)

    local function make_table(rows, columns)
      local result = { "|" .. ("title|"):rep(columns), "|" .. ("---|"):rep(columns) }
      for _ = 3, rows do
        result[#result + 1] = "|" .. ("a|"):rep(columns)
      end
      return result
    end

    -- One row above the per-buffer budget (64 rows × 16 cells) is enough
    -- to exercise the fallback without timing a near-limit parser run.
    local large_rows = 65
    local large = make_table(large_rows, 16)
    local small = make_table(3, 2)
    large[#large + 1] = ""
    vim.list_extend(large, small)
    api.nvim_buf_set_lines(0, 0, -1, false, large)
    local large_tick = api.nvim_buf_get_changedtick(0)
    igneous.setup({ render_tables = true })
    drain()
    local padded = mark_rows()
    assert(padded[large_rows + 4], "rejecting a large table must leave room to align a later small table")
    for row in pairs(padded) do
      assert(row > large_rows, "an oversized table must fall back as a whole")
    end
    assert(api.nvim_buf_get_changedtick(0) == large_tick)
    assert(vim.deep_equal(api.nvim_buf_get_lines(0, 0, -1, false), large))

    local several = make_table(64, 16)
    several[#several + 1] = ""
    vim.list_extend(several, make_table(3, 2))
    api.nvim_buf_set_lines(0, 0, -1, false, several)
    -- Reattach from the normal entry point to exercise a complete repaint.
    vim.cmd.IgneousToggle()
    vim.cmd.IgneousToggle()
    drain()
    padded = mark_rows()
    assert(padded[3] and padded[64], "a table at the cell budget can align in full")
    assert(not padded[68], "later tables must share the same buffer budget")
    igneous.teardown()
    return true
  end
  return
end

local channel = vim.fn.jobstart({
  vim.v.progpath,
  "--embed",
  "--clean",
  "-u",
  "NONE",
  "-i",
  "NONE",
  "-n",
  "--cmd",
  "lua dofile(vim.env.IGNEOUS_TABLE_TEST_CHILD)",
}, { rpc = true, env = { IGNEOUS_TABLE_TEST_CHILD = file } })
assert(channel > 0, "could not start child Neovim")
local ok, result = pcall(function()
  vim.rpcrequest(channel, "nvim_ui_attach", 100, 28, {})
  return vim.rpcrequest(channel, "nvim_exec_lua", 'return package.loaded["phase5-tables"]()', {})
end)
pcall(vim.rpcnotify, channel, "nvim_command", "qa!")
local exit = vim.fn.jobwait({ channel }, 2000)[1]
if exit == -1 then
  vim.fn.jobstop(channel)
end
assert(ok and result, vim.inspect(result))
assert(exit == 0, "embedded Neovim failed to quit")
print("A04 table checks passed (attached UI)")
