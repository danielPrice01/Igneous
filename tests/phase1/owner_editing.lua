-- G03 contributor fixture. Run with IGNEOUS_OWNER_PLUGINS pointing at the verified,
-- staged lockfile pack. Pass a plugin directory name or "joined"; omit for all profiles.
local api = vim.api
local plugins = { "nvim-treesitter", "nvim-treesitter-context", "nvim-lspconfig", "Comment.nvim", "mini.surround" }
local minimum = { ["nvim-treesitter"] = "0.12", ["nvim-lspconfig"] = "0.11.3" }
local source = {
  "# Fixture heading",
  "",
  "- Render sentinel",
  "",
  "**strong** text",
  "",
  "comment alpha",
  "comment beta",
  "surround me",
}
for line = #source + 1, 48 do
  source[line] = "Body line " .. line
end

local function equal(expected, actual, context)
  assert(
    vim.deep_equal(expected, actual),
    ("%s: expected %s, got %s"):format(context, vim.inspect(expected), vim.inspect(actual))
  )
end

local function wait_for(context, predicate)
  assert(vim.wait(2000, predicate, 10), "timed out: " .. context)
end

local function keys(sequence)
  api.nvim_feedkeys(api.nvim_replace_termcodes(sequence, true, false, true), "xt", false)
end

local function load_plugin(pack, name)
  local dir = vim.fs.joinpath(pack, name)
  assert(vim.fn.isdirectory(dir) == 1, "missing staged plugin: " .. dir)
  vim.opt.runtimepath:prepend(dir)
  for _, script in ipairs(vim.fn.glob(vim.fs.joinpath(dir, "plugin/*"), false, true)) do
    if script:match("%.lua$") or script:match("%.vim$") then
      vim.cmd.source(vim.fn.fnameescape(script))
    end
  end
  return dir
end

-- Use the pinned lspconfig Marksman defaults with Neovim's in-process RPC transport.
-- No executable, installer, socket, or language-server download is needed.
local function marksman_transport(dispatchers)
  local responses = {
    initialize = { capabilities = { textDocumentSync = 1, completionProvider = {} } },
    ["textDocument/completion"] = { { label = "Fixture completion" } },
    shutdown = vim.NIL,
  }
  local closing, request_id = false, 0
  local function terminate()
    if not closing then
      closing = true
      vim.schedule(function()
        dispatchers.on_exit(0, 0)
      end)
    end
  end
  return {
    request = function(method, _, callback, replied)
      local response = assert(responses[method], "unexpected LSP request: " .. method)
      request_id = request_id + 1
      local id = request_id
      vim.schedule(function()
        if replied then
          replied(id)
        end
        callback(nil, response, id)
      end)
      return true, id
    end,
    notify = function(method, params)
      if method == "textDocument/didOpen" then
        vim.schedule(function()
          dispatchers.notification("textDocument/publishDiagnostics", {
            uri = params.textDocument.uri,
            diagnostics = {
              {
                range = { start = { line = 4, character = 0 }, ["end"] = { line = 4, character = 6 } },
                message = "Fixture diagnostic",
              },
            },
          })
        end)
      elseif method == "exit" then
        terminate()
      end
      return true
    end,
    is_closing = function()
      return closing
    end,
    terminate = terminate,
  }
end

local function check_lsp(buf)
  local clients = vim.lsp.get_clients({ bufnr = buf, name = "marksman" })
  equal(1, #clients, "Marksman attachment")
  local diagnostics = vim.diagnostic.get(buf)
  equal(1, #diagnostics, "Marksman diagnostic count")
  local diagnostic = diagnostics[1]
  equal({ "Fixture diagnostic", 4, 0 }, { diagnostic.message, diagnostic.lnum, diagnostic.col }, "diagnostic")
  local completion
  local requests = vim.lsp.buf_request(buf, "textDocument/completion", {
    textDocument = { uri = vim.uri_from_bufnr(buf) },
    position = { line = 4, character = 0 },
  }, function(err, items)
    assert(not err, vim.inspect(err))
    completion = items
  end)
  assert(requests[clients[1].id], "completion request was not sent to Marksman")
  wait_for("Marksman completion", function()
    return completion ~= nil
  end)
  equal({ { label = "Fixture completion" } }, completion, "completion result")
  equal("v:lua.vim.lsp.omnifunc", vim.bo[buf].omnifunc, "LSP omnifunc")
  return { diagnostic.message, diagnostic.lnum, diagnostic.col, completion, vim.bo[buf].omnifunc }
end

local function check_treesitter(win)
  vim.wo[win].foldmethod = "expr"
  vim.wo[win].foldexpr = "v:lua.vim.treesitter.foldexpr()"
  vim.wo[win].foldlevel = 99
  local captures = {}
  wait_for("Tree-sitter strong highlight", function()
    -- A redraw can schedule asynchronous parsing of the injected inline tree.
    vim.cmd.redraw()
    captures = {}
    for _, capture in ipairs(vim.treesitter.get_captures_at_pos(0, 4, 2)) do
      captures[#captures + 1] = capture.lang .. ":" .. capture.capture
    end
    return vim.tbl_contains(captures, "markdown_inline:markup.strong")
  end)
  api.nvim_win_set_cursor(win, { 1, 0 })
  vim.cmd.normal({ "zc", bang = true })
  local fold = { vim.fn.foldclosed(1), vim.fn.foldclosedend(1) }
  equal({ 1, #source }, fold, "Tree-sitter section fold")
  vim.cmd.normal({ "zo", bang = true })
  equal(-1, vim.fn.foldclosed(1), "Tree-sitter fold opens again")
  return { captures = captures, fold = fold, foldexpr = vim.wo[win].foldexpr }
end

local function check_context(win)
  api.nvim_win_set_cursor(win, { 20, 0 })
  vim.cmd.normal({ "zt", bang = true })
  keys("3j")
  api.nvim_exec_autocmds("CursorMoved", { buffer = api.nvim_win_get_buf(win) })
  local header
  wait_for("Tree-sitter Context heading", function()
    vim.cmd.redraw()
    for _, candidate in ipairs(api.nvim_list_wins()) do
      local config = api.nvim_win_get_config(candidate)
      if config.relative == "win" and config.win == win and config.focusable == false then
        local text = api.nvim_buf_get_lines(api.nvim_win_get_buf(candidate), 0, -1, false)
        if vim.deep_equal(text, { source[1] }) then
          header = {
            text = text,
            width = config.width,
            height = config.height,
            position = api.nvim_win_get_position(candidate),
          }
          return true
        end
      end
    end
    return false
  end)
  equal(win, api.nvim_get_current_win(), "context window preserves editing focus")
  equal(1, header.height, "one-line context window")
  return header
end

local function line(n)
  return api.nvim_buf_get_lines(0, n - 1, n, false)[1]
end

local function check_comment(win)
  local comment = "<!-- %s -->"
  local commentstring = vim.bo.commentstring
  api.nvim_win_set_cursor(win, { 7, 0 })
  keys("gcc")
  local commented = line(7)
  equal(comment:format(source[7]), commented, "Comment.nvim gcc")
  keys("gcc")
  equal(source[7], line(7), "Comment.nvim gcc restores the line")
  keys("Vjgc")
  local selection = { line(7), line(8) }
  equal({ comment:format(source[7]), comment:format(source[8]) }, selection, "Comment.nvim Visual gc")
  api.nvim_win_set_cursor(win, { 7, 0 })
  keys("Vjgc")
  equal({ source[7], source[8] }, { line(7), line(8) }, "Comment.nvim Visual gc restores the selection")
  equal(commentstring, vim.bo.commentstring, "Comment.nvim preserves commentstring")
  return { line = commented, selection = selection, commentstring = commentstring }
end

local function check_surround(win)
  api.nvim_win_set_cursor(win, { 9, 1 })
  keys("saiw)")
  local added = line(9)
  equal("(surround) me", added, "mini.surround adds around iw")
  api.nvim_win_set_cursor(win, { 9, 2 })
  keys("sr)]")
  local replaced = line(9)
  equal("[surround] me", replaced, "mini.surround replaces paired delimiters")
  api.nvim_win_set_cursor(win, { 9, 2 })
  keys("sd]")
  equal(source[9], line(9), "mini.surround deletes paired delimiters")
  return { added, replaced }
end

local function run(root, pack, path, selected, order)
  if vim.tbl_contains(selected, "nvim-treesitter") then
    assert(vim.fn.has("nvim-0.12") == 1, "owner nvim-treesitter main pin requires Neovim 0.12+")
  end
  if vim.tbl_contains(selected, "nvim-lspconfig") then
    assert(vim.fn.has("nvim-0.11.3") == 1, "owner nvim-lspconfig pin requires Neovim 0.11.3+")
  end
  vim.opt.packpath = {}
  vim.opt.runtimepath:prepend(root)
  vim.o.scrolloff = 0
  vim.cmd("filetype plugin indent on")
  local project = require("igneous")
  local enabled = order ~= "disabled"
  if order ~= "plugins-first" then
    project.setup({ enabled = enabled })
  end
  local features = {}
  for _, name in ipairs(selected) do
    features[name] = load_plugin(pack, name)
  end
  if features["nvim-treesitter"] then
    -- The updater normally copies these queries to its install directory.
    -- Put the checked-out queries on the runtimepath without running an install.
    vim.opt.runtimepath:prepend(vim.fs.joinpath(features["nvim-treesitter"], "runtime"))
    equal(2, vim.fn.exists(":TSInstall"), "nvim-treesitter command loaded")
    local query = api.nvim_get_runtime_file("queries/markdown_inline/highlights.scm", false)[1]
    equal(
      vim.fs.joinpath(features["nvim-treesitter"], "runtime/queries/markdown_inline/highlights.scm"),
      query,
      "pinned highlight query"
    )
  end
  if features["Comment.nvim"] then
    require("Comment").setup()
  end
  if features["mini.surround"] then
    require("mini.surround").setup()
  end
  local attaches, detaches = 0, 0
  if features["nvim-lspconfig"] then
    local config = vim.lsp.config.marksman
    equal({ "marksman", "server" }, config.cmd, "pinned lspconfig Marksman executable")
    assert(vim.tbl_contains(config.root_markers, ".marksman.toml"), "missing Marksman root marker")
    api.nvim_create_autocmd("LspAttach", {
      callback = function()
        attaches = attaches + 1
      end,
    })
    api.nvim_create_autocmd("LspDetach", {
      callback = function()
        detaches = detaches + 1
      end,
    })
    vim.lsp.config("marksman", { cmd = marksman_transport })
    vim.lsp.enable("marksman")
  end

  vim.cmd.edit(vim.fn.fnameescape(path))
  local buf, win = api.nvim_get_current_buf(), api.nvim_get_current_win()
  equal("markdown", vim.bo[buf].filetype, "fixture filetype")
  if features["nvim-treesitter"] or features["nvim-treesitter-context"] then
    vim.treesitter.start(buf)
  end
  if features["nvim-lspconfig"] then
    wait_for("Marksman attach and publish", function()
      return attaches == 1 and #vim.diagnostic.get(buf) == 1
    end)
    equal(
      vim.fn.resolve(vim.fs.dirname(path)),
      vim.lsp.get_clients({ bufnr = buf, name = "marksman" })[1].root_dir,
      "Marksman root"
    )
  end
  if order == "plugins-first" then
    project.setup()
  end

  local function check_marker(rendered)
    api.nvim_win_set_cursor(win, { 1, 0 })
    vim.cmd.normal({ "zt", bang = true })
    wait_for("onscreen source marker with expected presentation", function()
      vim.cmd.redraw()
      local pos = vim.fn.screenpos(win, 3, 1)
      local ns = api.nvim_get_namespaces()["igneous.render"]
      local painted = ns ~= nil and #api.nvim_buf_get_extmarks(buf, ns, { 2, 0 }, { 2, 0 }, {}) > 0
      return vim.fn.screenstring(pos.row, pos.col) == "-" and painted == rendered
    end)
  end
  check_marker(enabled)
  local results = {}
  if features["nvim-treesitter"] then
    results.treesitter = check_treesitter(win)
  end
  if features["nvim-treesitter-context"] then
    results.context = check_context(win)
  end
  if features["nvim-lspconfig"] then
    results.lsp = check_lsp(buf)
  end
  if features["Comment.nvim"] then
    results.comment = check_comment(win)
  end
  if features["mini.surround"] then
    results.surround = check_surround(win)
  end
  equal(source, api.nvim_buf_get_lines(buf, 0, -1, false), "source after round-trip edits")
  project.teardown()
  check_marker(false)
  if features["nvim-lspconfig"] then
    equal(results.lsp, check_lsp(buf), "LSP still works after Igneous teardown")
    equal({ 1, 0 }, { attaches, detaches }, "Igneous did not detach or restart LSP")
    vim.lsp.enable("marksman", false)
    wait_for("Marksman detach", function()
      return detaches == 1 and #vim.lsp.get_clients({ name = "marksman" }) == 0
    end)
  end
  equal("", vim.v.errmsg, "no reported Neovim errors")
  return results
end

if ... == "rpc-fixture" then
  return run
end

local file = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p")
local root = vim.fs.dirname(vim.fs.dirname(vim.fs.dirname(file)))
local pack = vim.env.IGNEOUS_OWNER_PLUGINS
assert(pack and pack ~= "", "set IGNEOUS_OWNER_PLUGINS to the verified owner plugin pack")
pack = vim.fn.fnamemodify(pack, ":p")
local requested = (arg or {})[1]
assert(not requested or requested == "joined" or vim.tbl_contains(plugins, requested), "unknown owner editing profile")

local sandbox = vim.fn.tempname()
assert(vim.fn.mkdir(sandbox, "p") == 1, "cannot create owner editing fixture directory")
local path = vim.fs.joinpath(sandbox, "owner editing.md")
local function isolated(selected, order)
  local channel = vim.fn.jobstart(
    { vim.v.progpath, "--headless", "--embed", "--clean", "-u", "NONE", "-i", "NONE", "-n", "--noplugin" },
    {
      rpc = true,
      env = {
        XDG_CONFIG_HOME = sandbox,
        XDG_DATA_HOME = sandbox,
        XDG_STATE_HOME = sandbox,
        XDG_CACHE_HOME = sandbox,
      },
    }
  )
  assert(channel > 0, "cannot start isolated Neovim child")
  local ok, result = xpcall(function()
    vim.rpcrequest(channel, "nvim_ui_attach", 100, 24, {})
    return vim.rpcrequest(
      channel,
      "nvim_exec_lua",
      [[
      local file = select(1, ...)
      return assert(loadfile(file))("rpc-fixture")(select(2, ...))
    ]],
      { file, root, pack, path, selected, order }
    )
  end, debug.traceback)
  vim.fn.jobstop(channel)
  vim.fn.jobwait({ channel }, 2000)
  assert(ok, table.concat(selected, ", ") .. " / " .. order .. ": " .. tostring(result))
  return result
end

local ok, failure = xpcall(function()
  equal(0, vim.fn.writefile(source, path), "write Markdown fixture")
  equal(0, vim.fn.writefile({}, vim.fs.joinpath(sandbox, ".marksman.toml")), "write Marksman root marker")
  local supported = vim.tbl_filter(function(name)
    local floor = minimum[name]
    if floor and vim.fn.has("nvim-" .. floor) == 0 then
      print(("UNSUPPORTED %s: owner pin requires Neovim %s or newer"):format(name, floor))
      return false
    end
    return true
  end, plugins)
  if requested and requested ~= "joined" then
    assert(vim.tbl_contains(supported, requested), "requested pin does not support this Neovim version")
  end
  local profiles = requested and { requested } or vim.list_extend(vim.deepcopy(supported), { "joined" })
  for _, profile in ipairs(profiles) do
    local selected = profile == "joined" and supported or { profile }
    local baseline = isolated(selected, "disabled")
    for _, order in ipairs({ "project-first", "plugins-first" }) do
      equal(baseline, isolated(selected, order), profile .. " / " .. order .. " vs disabled")
      print("G03 owner " .. profile .. " / " .. order .. " matches disabled baseline")
    end
  end
  equal(source, vim.fn.readfile(path), "fixture file on disk")
end, debug.traceback)
vim.fn.delete(sandbox, "rf")
if not ok then
  error(failure, 0)
end
