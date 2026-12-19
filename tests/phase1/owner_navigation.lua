-- G03 contributor fixture: IGNEOUS_OWNER_PLUGINS points to verified plugin trees,
-- with their Lazy directory names. Run this absolute script with:
-- nvim --headless -u NONE -i NONE -n --noplugin -l /path/to/owner_navigation.lua
-- An optional plugin directory name or "combined" selects a subset.
-- Telescope's file and grep cases require ripgrep on PATH.
local api = vim.api
local fixture = {}
local plugins = { "telescope.nvim", "neo-tree.nvim", "oil.nvim", "flash.nvim", "harpoon" }
local orderings = { "disabled", "igneous-first", "plugins-first" }
local note = { "# Navigation", "", "- **needle** remains at its source column" }

local function equal(expected, actual, context)
  assert(
    vim.deep_equal(expected, actual),
    ("%s: expected %s, got %s"):format(context, vim.inspect(expected), vim.inspect(actual))
  )
end

local function await(context, predicate)
  assert(vim.wait(3000, predicate, 10), "Timed out: " .. context)
end

local function edit(path)
  vim.cmd.edit(vim.fn.fnameescape(path))
end

local function keys(input)
  api.nvim_feedkeys(api.nvim_replace_termcodes(input, true, false, true), "xt", false)
end

local function current_file(path)
  return api.nvim_buf_get_name(0) == path
end

local function check_marker(rendered)
  api.nvim_win_set_cursor(0, { 1, 0 })
  await("Markdown list marker has expected presentation", function()
    vim.cmd.redraw()
    local cell = vim.fn.screenpos(0, 3, 1)
    local ns = api.nvim_get_namespaces()["igneous.render"]
    local painted = ns ~= nil and #api.nvim_buf_get_extmarks(0, ns, { 2, 0 }, { 2, 0 }, {}) > 0
    return vim.fn.screenstring(cell.row, cell.col) == "-" and painted == rendered
  end)
end

local function file_manager_buffer(filetype)
  local buf = api.nvim_get_current_buf()
  equal(filetype, vim.bo[buf].filetype, "file manager buffer type")
  local ns = api.nvim_get_namespaces()["igneous.render"]
  if ns then
    equal({}, api.nvim_buf_get_extmarks(buf, ns, 0, -1, {}), "file manager has no Igneous rendering")
  end
end

local configure = {
  ["telescope.nvim"] = function()
    assert(vim.fn.executable("rg") == 1, "Telescope fixture requires ripgrep")
    vim.cmd.runtime("plugin/telescope.lua")
    require("telescope").setup({ defaults = { initial_mode = "normal" } })
  end,
  ["neo-tree.nvim"] = function()
    require("neo-tree").setup({
      enable_git_status = false,
      enable_diagnostics = false,
      filesystem = { hijack_netrw_behavior = "disabled" },
    })
    vim.cmd.runtime("plugin/neo-tree.lua")
  end,
  ["oil.nvim"] = function()
    require("oil").setup({
      default_file_explorer = false,
      columns = {},
      delete_to_trash = false,
      lsp_file_methods = { enabled = false },
    })
  end,
  ["flash.nvim"] = function()
    local flash = require("flash")
    flash.setup({ modes = { search = { enabled = false }, char = { enabled = false } } })
    vim.keymap.set("n", "s", function()
      flash.jump({ pattern = "needle", labels = "q", label = { uppercase = false } })
    end)
  end,
  harpoon = function()
    local data = vim.fn.stdpath("data")
    assert(type(data) == "string")
    vim.fn.mkdir(data, "p")
    local harpoon = require("harpoon")
    harpoon:setup()
    vim.keymap.set("n", "<F5>", function()
      harpoon:list():add()
    end)
    for index, lhs in ipairs({ "<F6>", "<F7>" }) do
      vim.keymap.set("n", lhs, function()
        harpoon:list():select(index)
      end)
    end
  end,
}

local scenarios = {
  ["telescope.nvim"] = function(directory, path)
    local builtin = require("telescope.builtin")
    local function pick(picker, prompt, grep)
      local prompt_buf
      local opts = {
        cwd = directory,
        default_text = prompt,
        previewer = false,
        attach_mappings = function(buf)
          prompt_buf = buf
          return true
        end,
      }
      if grep then
        opts.additional_args = { "--no-config" }
      else
        opts.find_command = { "rg", "--no-config", "--files" }
      end
      picker(opts)
      await("Telescope result for " .. prompt, function()
        if not prompt_buf then
          return false
        end
        local entry = require("telescope.actions.state").get_selected_entry()
        return entry ~= nil
          and vim.fs.basename(entry.filename or entry.value) == "navigation.md"
          and (not grep or entry.lnum == 3)
      end)
      require("telescope.actions").select_default(prompt_buf)
      equal(path, api.nvim_buf_get_name(0), "Telescope opens selected result")
    end
    edit(directory .. "/other.md")
    pick(builtin.find_files, "nvgt")
    edit(directory .. "/other.md")
    pick(builtin.live_grep, "needle", true)
    -- The pin passes ripgrep's one-based column directly to the cursor API.
    equal({ 3, 5 }, api.nvim_win_get_cursor(0), "Telescope grep opens match as in the disabled baseline")
  end,
  ["neo-tree.nvim"] = function(directory, path, _, check_index)
    local target = directory .. "/tree-entry.md"
    local renamed = directory .. "/tree-renamed.md"
    equal(0, vim.fn.writefile({ "# Tree entry" }, target), "write tree fixture")
    check_index("tree-entry.md", true)
    vim.cmd.Neotree({ "filesystem", "focus", "dir=" .. directory })
    local state = require("neo-tree.sources.manager").get_state("filesystem")
    local renderer = require("neo-tree.ui.renderer")
    local function focus(file)
      await("Neo-tree lists " .. file, function()
        local tree = state.tree
        return tree ~= nil and tree:get_node(file) ~= nil
      end)
      api.nvim_set_current_win(state.winid)
      renderer.focus_node(state, file)
      equal(file, state.tree:get_node():get_id(), "Neo-tree selected entry")
      file_manager_buffer("neo-tree")
    end
    focus(target)
    keys("<CR>")
    await("Neo-tree opens selected Markdown file", function()
      return current_file(target)
    end)
    focus(target)
    -- Answer the prompts at Neo-tree's UI boundary; the mappings, disk
    -- operations and resulting tree refresh still run through Neo-tree.
    local inputs = require("neo-tree.ui.inputs")
    local input, confirm = inputs.input, inputs.confirm
    inputs.input = function(_, name, callback)
      equal("tree-entry.md", name, "Neo-tree rename prompt default")
      callback("tree-renamed.md")
    end
    keys("r")
    inputs.input = input
    focus(renamed)
    equal(0, vim.fn.filereadable(target), "Neo-tree removed old name")
    equal({ "# Tree entry" }, vim.fn.readfile(renamed), "Neo-tree rename preserved contents")
    check_index("tree-entry.md", false)
    check_index("tree-renamed.md", true)
    inputs.confirm = function(_, callback)
      callback(true)
    end
    keys("d")
    inputs.confirm = confirm
    await("Neo-tree deletes the selected file and refreshes the tree", function()
      return vim.fn.filereadable(renamed) == 0 and state.tree:get_node(renamed) == nil
    end)
    check_index("tree-renamed.md", false)
    vim.cmd.Neotree("close")
    edit(path)
  end,
  ["oil.nvim"] = function(directory, path, _, check_index)
    local oil = require("oil")
    local target = directory .. "/oil-entry.md"
    local renamed = directory .. "/oil-renamed.md"
    equal(0, vim.fn.writefile({ "# Oil entry" }, target), "write Oil fixture")
    check_index("oil-entry.md", true)
    local function find(name)
      local line
      await("Oil lists " .. name .. " in an editable buffer", function()
        -- A reopened directory can show cached rows while Oil reloads it.
        if vim.bo.filetype ~= "oil" or not vim.bo.modifiable then
          return false
        end
        for row = 1, api.nvim_buf_line_count(0) do
          local entry = oil.get_entry_on_line(0, row)
          if entry and entry.name == name then
            line = row
            return true
          end
        end
        return false
      end)
      assert(line)
      return line
    end
    local function save()
      local done, failure = false, nil
      oil.save({ confirm = false }, function(err)
        failure = err
        done = true
      end)
      await("Oil saves directory edits", function()
        return done
      end)
      equal(nil, failure, "Oil save")
    end
    oil.open(directory)
    local row = find("navigation.md")
    file_manager_buffer("oil")
    api.nvim_win_set_cursor(0, { row, 0 })
    keys("<CR>")
    await("Oil opens selected Markdown file", function()
      return current_file(path)
    end)
    oil.open(directory)
    row = find("oil-entry.md")
    local line = api.nvim_buf_get_lines(0, row - 1, row, false)[1]
    api.nvim_buf_set_lines(0, row - 1, row, false, { (line:gsub("oil%-entry%.md", "oil-renamed.md")) })
    save()
    equal(0, vim.fn.filereadable(target), "Oil removed old name")
    equal({ "# Oil entry" }, vim.fn.readfile(renamed), "Oil rename preserved contents")
    check_index("oil-entry.md", false)
    check_index("oil-renamed.md", true)
    row = find("oil-renamed.md")
    api.nvim_buf_set_lines(0, row - 1, row, false, {})
    save()
    equal(0, vim.fn.filereadable(renamed), "Oil deleted selected file")
    check_index("oil-renamed.md", false)
    file_manager_buffer("oil")
    edit(path)
  end,
  ["flash.nvim"] = function(_, path, enabled)
    edit(path)
    local function jump(rendered)
      check_marker(rendered)
      keys("sq")
      equal({ 3, 4 }, api.nvim_win_get_cursor(0), "Flash jumps to the original byte column")
    end
    jump(enabled)
    if enabled then
      vim.cmd.IgneousToggle()
      jump(false)
      vim.cmd.IgneousToggle()
      jump(true)
    end
  end,
  harpoon = function(directory, path)
    local other = directory .. "/other.md"
    edit(path)
    api.nvim_win_set_cursor(0, { 3, 4 })
    keys("<F5>")
    edit(other)
    keys("<F5>")
    equal(2, require("harpoon"):list():length(), "Harpoon added both Markdown files")
    keys("<F6>")
    equal(true, current_file(path), "Harpoon selects the first marked file")
    equal({ 3, 4 }, api.nvim_win_get_cursor(0), "Harpoon restores the marked source position")
    keys("<F7>")
    equal(true, current_file(other), "Harpoon selects the second marked file")
  end,
}

function fixture.run(root, pack, directory, selected, order)
  directory = vim.fn.resolve(directory)
  vim.cmd.cd(vim.fn.fnameescape(directory))
  vim.opt.runtimepath:prepend(root)
  vim.cmd("filetype on")
  for _, name in ipairs(vim.list_extend({ "plenary.nvim", "nui.nvim", "nvim-web-devicons" }, selected)) do
    local path = pack .. "/" .. name
    assert(vim.fn.isdirectory(path) == 1, "Missing verified plugin tree: " .. path)
    vim.opt.runtimepath:prepend(path)
  end
  local enabled = order ~= "disabled"
  local manager = vim.tbl_contains(selected, "neo-tree.nvim") or vim.tbl_contains(selected, "oil.nvim")
  local observe_index = enabled and manager
  local project = require("igneous")
  local backend = observe_index and vim.env.IGNEOUS_TEST_BACKEND
  assert(not observe_index or backend, "owner verifier must provide the Phase 2 backend executable")
  local config = { backend = backend or false }
  if order == "igneous-first" then
    project.setup(config)
  end
  for _, name in ipairs(selected) do
    configure[name]()
  end
  local path = directory .. "/navigation.md"
  equal(0, vim.fn.writefile(note, path), "write navigation fixture")
  equal(0, vim.fn.writefile({ "# Other file" }, directory .. "/other.md"), "write second fixture")
  edit(path)
  equal("markdown", vim.bo.filetype, "fixture filetype")
  if order == "plugins-first" then
    project.setup(config)
  end
  local function check_index(relative, present)
    if observe_index then
      await("live index membership for " .. relative, function()
        return project._workspace_contains(relative) == present
      end)
    end
  end
  if observe_index then
    vim.cmd.IgneousRefresh()
    check_index("navigation.md", true)
  end
  check_marker(enabled)
  for _, name in ipairs(selected) do
    local ok, failure = xpcall(function()
      scenarios[name](directory, path, enabled, check_index)
      equal(note, vim.fn.readfile(path), "navigation note preserved on disk")
      edit(path)
      equal(note, api.nvim_buf_get_lines(0, 0, -1, false), "navigation source preserved in editor")
      equal(false, vim.bo.modified, "navigation buffer not modified")
    end, debug.traceback)
    assert(ok, name .. ": " .. tostring(failure))
  end
  if enabled then
    project.teardown()
  end
end

if ... == "rpc-fixture" then
  return fixture
end

local filename = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p")
local root = vim.fs.dirname(vim.fs.dirname(vim.fs.dirname(filename)))
local pack = assert(vim.env.IGNEOUS_OWNER_PLUGINS, "Set IGNEOUS_OWNER_PLUGINS to the verified owner plugin pack")
pack = vim.fn.fnamemodify(pack, ":p")

local function run(selected, order, directory)
  local env = {}
  for _, name in ipairs({ "CONFIG_HOME", "CONFIG_DIRS", "DATA_HOME", "DATA_DIRS", "STATE_HOME", "CACHE_HOME" }) do
    local path = directory .. "/" .. name:lower()
    vim.fn.mkdir(path, "p")
    env["XDG_" .. name] = path
  end
  local workspace = directory .. "/workspace"
  vim.fn.mkdir(workspace, "p")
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
  }, { rpc = true, cwd = workspace, env = env })
  assert(channel > 0, "Cannot start isolated Neovim")
  local ok, failure = xpcall(function()
    vim.rpcrequest(channel, "nvim_ui_attach", 100, 30, {})
    local result = directory .. "/result"
    vim.rpcnotify(
      channel,
      "nvim_exec_lua",
      [[
        local script, result, root, pack, workspace, selected, order = ...
        vim.schedule(function()
          local errors = {}
          vim.notify = function(message, level)
            if level == vim.log.levels.ERROR then
              errors[#errors + 1] = tostring(message)
            end
          end
          local ok, failure = xpcall(function()
            assert(loadfile(script))("rpc-fixture").run(root, pack, workspace, selected, order)
          end, debug.traceback)
          if not ok then
            errors[#errors + 1] = failure
          end
          local pending = result .. ".pending"
          vim.fn.writefile(vim.split(table.concat(errors, "\n"), "\n", { trimempty = true }), pending)
          vim.fn.rename(pending, result)
        end)
      ]],
      { filename, result, root, pack, workspace, selected, order }
    )
    assert(
      vim.wait(20000, function()
        return vim.fn.filereadable(result) == 1
      end, 10),
      "Timed out waiting for isolated Neovim"
    )
    local errors = vim.fn.readfile(result)
    assert(#errors == 0, table.concat(errors, "\n"))
  end, debug.traceback)
  vim.fn.jobstop(channel)
  vim.fn.jobwait({ channel }, 2000)
  local label = table.concat(selected, " + ") .. " / " .. order
  if ok then
    print("PASS " .. label)
  else
    print("FAIL " .. label .. ": " .. tostring(failure))
  end
  return ok
end

local available = {}
for _, name in ipairs(plugins) do
  if name == "telescope.nvim" and vim.fn.has("nvim-0.11") == 0 then
    print("UNSUPPORTED telescope.nvim: pinned revision requires Neovim >= 0.11 (README minimum: 0.11.7)")
  else
    available[#available + 1] = name
  end
end
local groups = {}
for _, name in ipairs(available) do
  if not arg[1] or arg[1] == name then
    groups[#groups + 1] = { name }
  end
end
if not arg[1] or arg[1] == "combined" then
  groups[#groups + 1] = available
end
assert(#groups > 0 or vim.tbl_contains(plugins, arg[1]), "Unknown navigation fixture: " .. tostring(arg[1]))

local base = vim.fn.tempname()
local failures = 0
local ok, failure = xpcall(function()
  for index, group in ipairs(groups) do
    for _, order in ipairs(orderings) do
      local directory = base .. "/" .. index .. "/" .. order
      vim.fn.mkdir(directory, "p")
      if not run(group, order, directory) then
        failures = failures + 1
      end
    end
  end
end, debug.traceback)
vim.fn.delete(base, "rf")
assert(ok, failure)
assert(failures == 0, failures .. " owner navigation scenarios failed")
