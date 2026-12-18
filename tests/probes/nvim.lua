-- Exercise the stock Markdown parser and scoped rendering APIs on a scratch buffer.
local api = vim.api
local buffer = api.nvim_create_buf(false, true)
api.nvim_buf_set_lines(buffer, 0, -1, false, { "# Probe" })
local tree = vim.treesitter.get_parser(buffer, "markdown"):parse()[1]
assert(tree:root():type() == "document")

local namespace = api.nvim_create_namespace("igneous-phase0-probe")
local mark = api.nvim_buf_set_extmark(buffer, namespace, 0, 0, {
  virt_text = { { "heading", "Title" } },
  virt_text_pos = "inline",
})
local position = api.nvim_buf_get_extmark_by_id(buffer, namespace, mark, { details = true })
assert(position[3].virt_text_pos == "inline")
api.nvim_buf_clear_namespace(buffer, namespace, 0, -1)
assert(#api.nvim_buf_get_extmarks(buffer, namespace, 0, -1, {}) == 0)
assert(api.nvim_buf_get_lines(buffer, 0, -1, false)[1] == "# Probe")
api.nvim_buf_delete(buffer, { force = true })
