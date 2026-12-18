-- Contributor-only G03 fixture. IGNEOUS_OWNER_PLUGINS must point to staged,
-- lockfile-verified checkouts (original directory names). Habamax ships with Neovim.
-- Run with nvim --headless --clean -u NONE -i NONE -n -l
-- tests/phase1/owner_presentation.lua [combined|<plugin directory name>|habamax].
local api = vim.api
local filename = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p")
local root = vim.fs.dirname(vim.fs.dirname(vim.fs.dirname(filename)))
local plugins = { "nvim-web-devicons", "lualine.nvim", "bufferline.nvim", "FloatingWindow", "home" }
local source = { "# Fixture", "", "- Owner presentation" }
local note, other = "fixture-note.md", "fixture-other.md"
local ui_width, ui_height = 120, 28

local function equal(expected, actual, context)
  assert(vim.deep_equal(expected, actual), context .. ": differs from expected")
end

local function contains(text, fragment, context)
  assert(text:find(fragment, 1, true), context .. ": missing " .. fragment)
end

local function screen_row(row)
  local cells = {}
  for col = 1, vim.o.columns do
    cells[col] = vim.fn.screenstring(row, col)
  end
  return vim.trim(table.concat(cells))
end

local function screen()
  vim.cmd.redraw()
  local rows = {}
  for row = 1, vim.o.lines do
    rows[row] = screen_row(row)
  end
  return table.concat(rows, "\n")
end

local function first_cell(line)
  vim.cmd.redraw()
  local pos = vim.fn.screenpos(0, line, 1)
  return vim.fn.screenstring(pos.row, pos.col)
end

local function setup_child(pack, profile, order)
  local fixture = {}
  local enabled = {}
  local project = order ~= "baseline"
  local function setup_project()
    vim.opt.runtimepath:prepend(root)
    require("igneous").setup()
  end

  fixture.ready, fixture.startup_error = xpcall(function()
    vim.cmd("filetype plugin indent on")
    vim.o.termguicolors = true
    vim.o.ambiwidth = "single"
    vim.o.number = true
    vim.o.laststatus = 2
    for _, name in ipairs(plugins) do
      if profile == "combined" or profile == name then
        local path = vim.fs.joinpath(pack, name)
        assert(vim.fn.isdirectory(path) == 1, "missing staged checkout: " .. name)
        vim.opt.runtimepath:append(path)
        enabled[name] = true
      end
    end

    if order == "project-first" then
      setup_project()
    end
    vim.cmd.colorscheme("habamax")
    if enabled["nvim-web-devicons"] then
      require("nvim-web-devicons").setup()
    end
    if enabled["lualine.nvim"] then
      require("lualine").setup({
        sections = { lualine_a = { "mode" }, lualine_b = { "filename" }, lualine_c = {} },
      })
    end
    if enabled["bufferline.nvim"] then
      require("bufferline").setup({ options = { show_buffer_icons = enabled["nvim-web-devicons"] } })
    end
    if enabled.FloatingWindow then
      require("floatingwin").setup()
    end
    if enabled.home then
      require("home").setup()
    end
    if order == "plugins-first" then
      setup_project()
    end
  end, debug.traceback)

  local function press(key)
    api.nvim_feedkeys(api.nvim_replace_termcodes(key, true, false, true), "xt", false)
  end

  local function check_marker(rendered)
    assert(
      vim.wait(1000, function()
        local ns = api.nvim_get_namespaces()["igneous.render"]
        local painted = ns ~= nil and #api.nvim_buf_get_extmarks(0, ns, { 2, 0 }, { 2, 0 }, {}) > 0
        return first_cell(3) == "-" and painted == rendered
      end, 10),
      "Markdown list marker had unexpected presentation"
    )
    equal(source, api.nvim_buf_get_lines(0, 0, -1, false), "Markdown source")
  end

  local function check_theme()
    equal("habamax", vim.g.colors_name, "active colorscheme")
    local group = api.nvim_get_hl(0, { name = "@markup.heading", link = true })
    equal("Title", group.link, "Markdown heading highlight keeps its theme link")
    return api.nvim_get_hl(0, { name = "Title", link = false })
  end

  local function lines(current)
    local result = {}
    if enabled["lualine.nvim"] then
      assert(
        vim.wait(1000, function()
          vim.cmd("redrawstatus")
          vim.cmd.redraw()
          result.status = screen_row(vim.o.lines - 1)
          return result.status:find("NORMAL", 1, true) ~= nil and result.status:find(current, 1, true) ~= nil
        end, 10),
        "lualine did not draw Normal mode and the current filename"
      )
      contains(vim.o.statusline, "lualine", "lualine statusline expression")
    end
    if enabled["bufferline.nvim"] then
      local drawn = vim.wait(1000, function()
        vim.cmd("redrawtabline")
        vim.cmd.redraw()
        result.tab = screen_row(1)
        return result.tab:find(note, 1, true) ~= nil and result.tab:find(other, 1, true) ~= nil
      end, 10)
      assert(drawn, "bufferline did not draw both fixture filenames: " .. result.tab)
      contains(vim.o.tabline, "bufferline", "bufferline tabline expression")
    end
    return result
  end

  function fixture.start()
    assert(fixture.ready, fixture.startup_error)
    assert(vim.v.vim_did_enter == 1, "fixture must run after startup")
    local initial = { theme = check_theme() }
    if enabled.home then
      local dashboard = api.nvim_get_current_buf()
      equal("nofile", vim.bo[dashboard].buftype, "Home startup buffer type")
      equal(false, vim.bo[dashboard].buflisted, "Home startup buffer is unlisted")
      equal(false, vim.wo.number, "Home hides line numbers")
      local dashboard_screen = screen()
      contains(dashboard_screen, "Restore Most Recent Session", "drawn Home startup actions")
      contains(dashboard_screen, "Open Session Picker", "drawn Home startup actions")
      assert(not package.loaded["igneous.presentation"], "Igneous attached to the Home startup screen")
      press("S")
      local picker = api.nvim_get_current_win()
      equal("editor", api.nvim_win_get_config(picker).relative, "Home session picker is a float")
      contains(screen(), "(empty)", "Home picker uses the empty fixture session directory")
      press("<Esc>")
      equal(false, api.nvim_win_is_valid(picker), "Home picker close mapping")
      equal(dashboard, api.nvim_get_current_buf(), "Home picker returns to the dashboard")
      press("q")
      equal(false, api.nvim_buf_is_valid(dashboard), "Home close mapping wipes the dashboard")
      equal(true, vim.wo.number, "Home restores line numbers")
      vim.cmd("LoadingScreen")
      dashboard = api.nvim_get_current_buf()
      vim.cmd.edit(note)
      equal(false, api.nvim_buf_is_valid(dashboard), "opening a file wipes the reopened dashboard")
      equal(true, vim.wo.number, "opening a file restores line numbers")
      for _, unnamed in ipairs(vim.fn.getbufinfo({ buflisted = 1 })) do
        if unnamed.name == "" then
          api.nvim_buf_delete(unnamed.bufnr, {})
        end
      end
    else
      vim.cmd.edit(note)
    end
    check_marker(project)

    if enabled["nvim-web-devicons"] then
      local icon, highlight = require("nvim-web-devicons").get_icon(note, "md")
      assert(icon and icon ~= "" and highlight and highlight ~= "", "missing Markdown devicon")
      local group = api.nvim_get_hl(0, { name = highlight, link = false })
      assert(group.fg, "Markdown devicon highlight has no color")
      initial.icon = { icon, highlight, group }
    end

    vim.cmd.badd(other)
    initial.lines = lines(note)
    if enabled["bufferline.nvim"] then
      if initial.icon then
        contains(initial.lines.tab, initial.icon[1], "devicon rendered by bufferline")
      end
      vim.cmd("BufferLineCycleNext")
      equal(other, vim.fn.expand("%:t"), "BufferLineCycleNext opens the other buffer")
      check_marker(project)
      initial.cycled = lines(other)
      vim.cmd("BufferLineCyclePrev")
      equal(note, vim.fn.expand("%:t"), "BufferLineCyclePrev returns to the note")
      equal(initial.lines, lines(note), "lines after cycling back")
    end

    if enabled.FloatingWindow then
      vim.cmd("FlWin")
      local buf = api.nvim_get_current_buf()
      equal("nofile", vim.bo[buf].buftype, "FloatingWindow buffer type")
      equal(false, vim.bo[buf].buflisted, "FloatingWindow buffer is unlisted")
      api.nvim_buf_set_lines(buf, 0, -1, false, source)
      vim.bo[buf].filetype = "markdown"
      check_marker(false)
    end
    return initial
  end

  function fixture.finish()
    vim.cmd.colorscheme("default")
    vim.cmd.colorscheme("habamax")
    local result = { theme = check_theme() }
    if enabled.FloatingWindow then
      local win = api.nvim_get_current_win()
      local buf = api.nvim_get_current_buf()
      local config = api.nvim_win_get_config(win)
      equal("editor", config.relative, "FloatingWindow remains a float")
      equal(math.floor(vim.o.columns * 0.5), config.width, "FloatingWindow resizes with the attached UI")
      equal(math.floor(vim.o.lines * 0.8), config.height, "FloatingWindow resizes vertically")
      check_marker(false)
      if enabled["bufferline.nvim"] then
        equal(2, #vim.fn.getbufinfo({ buflisted = 1 }), "scratch does not become a bufferline entry")
      end
      equal("NormalFloat:Normal,FloatBorder:Normal", vim.wo.winhighlight, "FloatingWindow theme links")
      result.float = { config.width, config.height, vim.wo.winhighlight }
      press("q")
      equal(false, api.nvim_win_is_valid(win), "FloatingWindow close mapping")
      equal(true, api.nvim_buf_is_valid(buf), "FloatingWindow retains its hidden buffer")
      equal(note, vim.fn.expand("%:t"), "FloatingWindow restores focus to the note")
    end

    check_marker(project)
    result.before_teardown = lines(note)
    if project then
      require("igneous").teardown()
    end
    check_marker(false)
    result.after_teardown = lines(note)
    equal("", vim.v.errmsg, "Neovim reported an error")
    return result
  end

  package.loaded["owner-presentation-fixture"] = fixture
end

if vim.env.IGNEOUS_OWNER_PRESENTATION_CHILD then
  setup_child(vim.env.IGNEOUS_OWNER_PLUGINS, vim.env.IGNEOUS_OWNER_PROFILE, vim.env.IGNEOUS_OWNER_ORDER)
  return
end

local pack = assert(vim.env.IGNEOUS_OWNER_PLUGINS, "set IGNEOUS_OWNER_PLUGINS to the staged plugin directory")
pack = vim.fn.fnamemodify(pack, ":p")

local function run(profile, order)
  local directory = vim.fn.tempname()
  assert(vim.fn.mkdir(directory, "p") == 1, "failed to create isolated workspace")
  local channel
  local ok, result = xpcall(function()
    for _, name in ipairs({ note, other }) do
      equal(0, vim.fn.writefile(source, vim.fs.joinpath(directory, name)), "write fixture")
    end
    local env = {
      HOME = directory,
      USERPROFILE = directory,
      TMPDIR = directory,
      TEMP = directory,
      XDG_CONFIG_HOME = vim.fs.joinpath(directory, "config"),
      XDG_DATA_HOME = vim.fs.joinpath(directory, "data"),
      XDG_STATE_HOME = vim.fs.joinpath(directory, "state"),
      XDG_CACHE_HOME = vim.fs.joinpath(directory, "cache"),
      XDG_CONFIG_DIRS = vim.fs.joinpath(directory, "system-config"),
      XDG_DATA_DIRS = vim.fs.joinpath(directory, "system-data"),
      SystemRoot = vim.env.SystemRoot,
      IGNEOUS_OWNER_PLUGINS = pack,
      IGNEOUS_OWNER_PROFILE = profile,
      IGNEOUS_OWNER_ORDER = order,
      IGNEOUS_OWNER_PRESENTATION_CHILD = filename,
    }
    channel = vim.fn.jobstart({
      vim.v.progpath,
      "--embed",
      "--clean",
      "-u",
      "NONE",
      "-i",
      "NONE",
      "-n",
      "--noplugin",
      "--cmd",
      "lua dofile(vim.env.IGNEOUS_OWNER_PRESENTATION_CHILD)",
    }, { cwd = directory, rpc = true, clear_env = true, env = env })
    assert(channel > 0, "could not start isolated Neovim")
    vim.rpcrequest(channel, "nvim_ui_attach", ui_width, ui_height, {})
    local function call(method)
      return vim.rpcrequest(channel, "nvim_exec_lua", 'return package.loaded["owner-presentation-fixture"][...]()', {
        method,
      })
    end
    local initial = call("start")
    vim.rpcrequest(channel, "nvim_ui_try_resize", 100, 26)
    local final = call("finish")
    for _, name in ipairs({ note, other }) do
      equal(source, vim.fn.readfile(vim.fs.joinpath(directory, name)), "fixture file on disk")
    end
    return { initial, final }
  end, debug.traceback)
  local exit_code
  if channel and channel > 0 then
    pcall(vim.rpcnotify, channel, "nvim_command", "qa!")
    exit_code = vim.fn.jobwait({ channel }, 2000)[1]
    if exit_code == -1 then
      vim.fn.jobstop(channel)
      vim.fn.jobwait({ channel }, 2000)
    end
  end
  vim.fn.delete(directory, "rf")
  assert(ok, profile .. " / " .. order .. ": " .. vim.inspect(result))
  equal(0, exit_code, profile .. " / " .. order .. ": fixture process exit")
  return result
end

local profiles = vim.list_extend({ "combined", "habamax" }, plugins)
local selected = (arg or {})[1]
if selected then
  assert(vim.tbl_contains(profiles, selected), "unknown owner presentation profile: " .. selected)
  profiles = { selected }
end
for _, profile in ipairs(profiles) do
  local baseline = run(profile, "baseline")
  print("G03 owner presentation: " .. profile .. " / baseline passed (attached UI)")
  for _, order in ipairs({ "plugins-first", "project-first" }) do
    equal(baseline, run(profile, order), profile .. " / " .. order .. ": presentation differs from baseline")
    print("G03 owner presentation: " .. profile .. " / " .. order .. " passed (attached UI)")
  end
end
