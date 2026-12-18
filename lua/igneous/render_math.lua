local M = {}

-- A small text preview for common symbols. This is not a TeX interpreter.
local symbols = {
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

---Add a text preview when the recognized expression can be displayed without
---guessing its meaning. Return true to accent the raw TeX in either case.
function M.paint(buf, namespace, node, source, ranges)
  local open, close = node:named_child(0), node:named_child(1)
  if not open or not close or node:has_error() then
    return false
  end
  local delimiter = vim.treesitter.get_node_text(open, source)
  if (delimiter ~= "$" and delimiter ~= "$$") or vim.treesitter.get_node_text(close, source) ~= delimiter then
    return false
  end
  local _, _, start_byte = node:start()
  local end_row, end_col, end_byte = node:end_()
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

  -- Formatting commands, grouped constructs, ambiguous currency spans and
  -- long expressions stay as editable, highlighted TeX.
  if #body <= 256 and not body:find("[{}$]") then
    local preview, count = vim.trim(body):gsub("%s+", " "):gsub("\\([A-Za-z]+)", symbols)
    if count > 0 and not preview:find("[\\%c]") then
      vim.api.nvim_buf_set_extmark(buf, namespace, end_row, end_col, {
        virt_text = { { "  → " .. preview, "@markup.math" } },
        virt_text_pos = "eol",
        virt_text_hide = true,
        priority = 90,
      })
    end
  end
  return true
end

return M
