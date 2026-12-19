local repo, backend, cli = arg[1], arg[2], arg[3]
vim.opt.runtimepath:prepend(repo)
local igneous = require("igneous")
local api = vim.api
local uv = vim.uv --[[@as table]]
local path = "papers/文 $(echo hello); note.PDF"
assert(vim.fn.mkdir("papers") == 1)
vim.fn.writefile({ "%PDF-1.5", "%%EOF" }, path)
vim.fn.writefile({ "imposter" }, "fake.pdf")
vim.fn.writefile({ "exclude: [private, hidden.pdf]" }, "config.yaml")
vim.env.IGNEOUS_CONFIG = vim.fs.joinpath(vim.fn.getcwd(), "config.yaml")
local system = vim.system
local launched, notice, missing, mutate
rawset(vim, "notify", function(message)
  if message:find("^Igneous:") then
    notice = message
  end
end)
rawset(vim, "system", function(argv, opts, done)
  if argv[1] == cli or argv[1] == backend then
    if mutate and argv[1] == cli then
      mutate()
    end
    return system(argv, opts, done)
  end
  if missing then
    error("unavailable viewer")
  end
  launched = argv
  return {}
end)
igneous.setup({ backend = backend, cli = cli })
assert(vim.fn.exists(":IgneousOpenPDF") == 2, "missing PDF command")
local function note(field)
  vim.fn.writefile({ "---", field, "---", "# Example" }, "source.md")
  vim.cmd("silent edit! source.md")
  vim.bo.filetype = "markdown"
end
local function attempt(error_text)
  launched, notice = nil, nil
  vim.cmd.IgneousOpenPDF()
  assert(
    vim.wait(5000, function()
      return launched ~= nil or notice ~= nil
    end),
    "PDF action did not finish"
  )
  if error_text then
    assert(not launched and tostring(notice):find(error_text, 1, true), notice or vim.inspect(launched))
  else
    assert(launched and vim.fs.normalize(launched[#launched]) == vim.fs.normalize(uv.fs_realpath(path)), notice)
    assert(#launched == (vim.fn.has("win32") == 1 and 3 or 2))
  end
end
local field = "pdf: '" .. path .. "'"
note(field)
attempt()
assert(not vim.bo.modified and vim.fn.readfile("source.md")[2] == field)
if vim.fn.has("win32") == 0 then
  local mode = assert(uv.fs_stat(path)).mode % 512
  assert(uv.fs_chmod(path, 493))
  attempt("executable")
  assert(uv.fs_chmod(path, mode))
end
missing = true
attempt("viewer")
missing = false
api.nvim_buf_set_lines(0, -1, -1, true, { "unsaved" })
attempt("saved")
for _, invalid in ipairs({
  "title: No",
  "pdf: 42",
  "pdf: [invalid",
  "pdf: https://example.org/p.pdf",
  "pdf: '/tmp/a.pdf'",
  "pdf: C:/a.pdf",
  "pdf: a.txt",
}) do
  note(invalid)
  attempt("pdf")
end
note("pdf: ../outside.pdf")
attempt("invalid workspace")
note("pdf: missing.pdf")
attempt("resolve")
for _, folder in ipairs({ ".git", ".igneous", "private" }) do
  assert(vim.fn.mkdir(folder) == 1)
  vim.fn.writefile({ "%PDF-1.5", "%%EOF" }, folder .. "/note.pdf")
  note("pdf: " .. folder .. "/note.pdf")
  attempt("excluded")
end
vim.fn.writefile({ "%PDF-1.5", "%%EOF" }, "hidden.pdf")
note("pdf: hidden.pdf")
attempt("excluded")
note("pdf: fake.pdf")
attempt("signature")
if uv.fs_symlink(uv.fs_realpath(path), "alias.pdf") then
  note("pdf: alias.pdf")
  attempt("resolve")
end
note(field)
mutate = function()
  vim.fn.writefile({ "changed" }, "source.md")
end
attempt("changed")
mutate = nil
note(field)
vim.cmd.IgneousOpenPDF()
igneous.teardown()
vim.wait(100)
assert(not launched and vim.fn.exists(":IgneousOpenPDF") == 0)
