local M = {}

-- Display common symbols without running a TeX interpreter.
local symbols = {
  eta = "η",
  zeta = "ζ",
  iota = "ι",
  kappa = "κ",
  nu = "ν",
  xi = "ξ",
  tau = "τ",
  upsilon = "υ",
  chi = "χ",
  psi = "ψ",
  Theta = "Θ",
  Lambda = "Λ",
  Xi = "Ξ",
  Pi = "Π",
  Phi = "Φ",
  Psi = "Ψ",
  Upsilon = "Υ",
  nabla = "∇",
  forall = "∀",
  exists = "∃",
  rightarrow = "→",
  leftarrow = "←",
  alpha = "α",
  beta = "β",
  gamma = "γ",
  delta = "δ",
  epsilon = "ε",
  theta = "θ",
  lambda = "λ",
  mu = "μ",
  pi = "π",
  rho = "ρ",
  sigma = "σ",
  phi = "φ",
  omega = "ω",
  Gamma = "Γ",
  Delta = "Δ",
  Sigma = "Σ",
  Omega = "Ω",
  sum = "∑",
  prod = "∏",
  int = "∫",
  infty = "∞",
  partial = "∂",
  cdot = "·",
  times = "×",
  pm = "±",
  leq = "≤",
  geq = "≥",
  neq = "≠",
  approx = "≈",
  ["in"] = "∈",
  to = "→",
}

local function in_one_range(ranges, first_byte, last_byte)
  -- Search the included ranges rather than treating a node's outer span as
  -- contiguous source. Quotes and lists can have excluded continuation text.
  local first, last = 1, #ranges
  while first <= last do
    local middle = math.floor((first + last) / 2)
    local range = ranges[middle]
    if first_byte < range[3] then
      last = middle - 1
    elseif first_byte >= range[6] then
      first = middle + 1
    else
      return last_byte <= range[6]
    end
  end
  return false
end

local function script_map(keys, glyphs)
  local map = {}
  for i, glyph in ipairs(vim.fn.split(glyphs, [[\zs]])) do
    map[keys:sub(i, i)] = glyph
  end
  return map
end

local scripts = {
  ["^"] = script_map("0123456789+-=()in", "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ⁱⁿ"),
  ["_"] = script_map(
    "0123456789+-=()aehijklmnoprstuvx",
    "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₐₑₕᵢⱼₖₗₘₙₒₚᵣₛₜᵤᵥₓ"
  ),
}

local function script(marker, value)
  local map = scripts[marker]
  for i = 1, #value do
    if not map[value:sub(i, i)] then
      return nil
    end
  end
  return (value:gsub(".", map))
end

-- Require a complete, bounded translation before hiding any source.
local function translate(body)
  if #body > 256 or body:find("[$#%%]") then
    return
  end
  local text = body:gsub("\\bar{([a-zA-Z])}", "%1̄"):gsub("\\frac{(%w)}{(%w)}", "(%1/%2)")
  text = text:gsub("\\([A-Za-z]+)", symbols)
  text = text:gsub("([_^]){([^{}\n]+)}", script):gsub("([_^])(%w)", script)
  if not text:find("[\\{}_^]") and not text:gsub("\n", ""):find("%c") then
    return text
  end
end

function M.paint(node, source, ranges, replace)
  local open, close = node:named_child(0), node:named_child(1)
  if not open or not close or node:has_error() then
    return false
  end
  local delimiter = vim.treesitter.get_node_text(open, source)
  if (delimiter ~= "$" and delimiter ~= "$$") or vim.treesitter.get_node_text(close, source) ~= delimiter then
    return false
  end
  local row, col, start_byte = node:start()
  local _, _, end_byte = node:end_()
  if not in_one_range(ranges, start_byte, end_byte) then
    return true
  end
  local expression = vim.treesitter.get_node_text(node, source)
  local body = expression:sub(#delimiter + 1, -#delimiter - 1)
  if
    vim.trim(body) == ""
    or (delimiter == "$" and (body:match("^%s") or body:match("%s$") or source:match("^%d", end_byte + 1)))
  then
    return false
  end

  local text = replace and translate(body)
  if text then
    local translated = vim.split(text, "\n", { plain = true })
    for i, line in ipairs(vim.split(expression, "\n", { plain = true })) do
      if #line > 0 then
        local value = translated[i]
        replace(row, col, col + #line, value ~= "" and value or nil, "@markup.math")
      end
      row, col = row + 1, 0
    end
  end
  return true
end

return M
