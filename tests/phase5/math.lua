local api = vim.api
local path = debug.getinfo(1, "S").source:sub(2)
vim.opt.runtimepath:prepend(vim.fn.fnamemodify(path, ":p:h:h:h"))

local igneous = require("igneous")
local buf = api.nvim_get_current_buf()
vim.bo[buf].filetype = "markdown"
local lines = {
  [[A $\alpha + x$ and $\times y$.]],
  "",
  "$$",
  [[\beta \leq \infty]],
  "$$",
  "",
  [[`$\alpha$`, \$5 and $10.]],
  "",
  [[Unknown: $\unknown{1}{2}$.]],
  "",
  [[Malformed: $\alpha{$ and unclosed $\beta]],
  "",
  "```markdown",
  [[$\alpha$]],
  "```",
  "",
  "> $$",
  [[> \alpha + x]],
  "> $$",
  "",
  [[> Single line $\beta + y$.]],
  "",
  [[Example: $\bar{d} = \frac{1}{n} \sum_{i=1}^{n} (F_i - N_i)$ and $x^2$.]],
  "",
  [[Unsupported: $\alpha + \unknown$ and $x^{not possible}$.]],
  "",
  [[$\frac{a}{b}^2$]],
}
api.nvim_buf_set_lines(buf, 0, -1, false, lines)
vim.bo[buf].modified = false
local tick, undo = api.nvim_buf_get_changedtick(buf), vim.fn.undotree()

local function marks()
  local result = {}
  local ns = api.nvim_get_namespaces()["igneous.render"]
  for _, mark in ipairs(ns and api.nvim_buf_get_extmarks(buf, ns, 0, -1, { details = true }) or {}) do
    local details = mark[4]
    if details.hl_group == "@markup.math" or (details.virt_text and details.virt_text[1][2] == "@markup.math") then
      result[#result + 1] = mark
    end
  end
  return result
end

local function drain()
  local done = false
  vim.schedule(function()
    done = true
  end)
  assert(vim.wait(500, function()
    return done
  end))
end

igneous.setup()
drain()
assert(#marks() == 0, "math is opt-in")
local get_string_parser = vim.treesitter.get_string_parser
-- Both bundled versions recognize math in Markdown; a LaTeX parser is optional.
local add = vim.treesitter.language.add
rawset(vim.treesitter.language, "add", function(lang, ...)
  if lang == "latex" then
    error("fixture: no LaTeX parser")
  end
  return add(lang, ...)
end)
igneous.setup({ render_math = true })
assert(
  vim.wait(500, function()
    return #marks() >= 6
  end),
  "opt-in math must repaint an already attached note"
)
rawset(vim.treesitter.language, "add", add)

local text, styled = {}, {}
for _, mark in ipairs(marks()) do
  local details = mark[4]
  if details.virt_text then
    assert(details.virt_text_pos == "inline", "math must display at its original location")
    text[mark[2] + 1] = (text[mark[2] + 1] or "") .. details.virt_text[1][1]
  else
    styled[mark[2] + 1] = true
  end
end
assert(text[1] and text[1]:find("α + x", 1, true) and text[1]:find("× y", 1, true), vim.inspect(text))
assert(text[4] == "β ≤ ∞", "display math replaces the body on the original line")
assert(styled[9] and not text[9], "unsupported expressions retain readable TeX")
assert(not text[11] and not text[7] and not text[14], "malformed/escaped/code examples should not get previews")
assert(styled[17] and not text[19], "quoted display math must not preview excluded quote prefixes")
assert(text[21] and text[21]:find("β + y", 1, true), "contiguous quoted math can still display a preview")

assert(text[23] == "d̄ = (1/n) ∑ᵢ₌₁ⁿ (Fᵢ - Nᵢ)x²", vim.inspect(text))
assert(not text[25], "unsupported symbols and scripts stay in source form")

assert(text[27] == "(a/b)²", "scripts must apply to the entire fraction")

local observed = {}
local watcher = api.nvim_create_autocmd("ModeChanged", {
  callback = function()
    observed[api.nvim_get_mode().mode] = #marks()
  end,
})
api.nvim_feedkeys(api.nvim_replace_termcodes("i<Esc>v<Esc>", true, false, true), "nx", false)
assert(observed.i == 0 and observed.v == 0, "native editing modes synchronously clear math")
drain()
assert(#marks() >= 6, "normal mode resumes math")
api.nvim_del_autocmd(watcher)

rawset(vim.treesitter, "get_string_parser", function()
  error("fixture: no Markdown parser")
end)
vim.cmd.IgneousToggle()
vim.cmd.IgneousToggle()
drain()
assert(#marks() == 0, "missing Markdown parser leaves source visible")
rawset(vim.treesitter, "get_string_parser", get_string_parser)
vim.cmd.IgneousToggle()
vim.cmd.IgneousToggle()
drain()
assert(#marks() >= 6, "parser recovery restores math")
igneous.setup({ render_math = false })
drain()
assert(#marks() == 0, "reconfiguration disables math without detaching the buffer")
igneous.teardown()
assert(api.nvim_buf_get_changedtick(buf) == tick and not vim.bo[buf].modified)
assert(vim.deep_equal(vim.fn.undotree(), undo))
assert(vim.deep_equal(api.nvim_buf_get_lines(buf, 0, -1, false), lines))
print("A03 math checks passed")
