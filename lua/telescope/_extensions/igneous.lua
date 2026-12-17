local telescope = require("telescope")
local actions = require("telescope.actions")
local state = require("telescope.actions.state")
local finders = require("telescope.finders")
local pickers = require("telescope.pickers")
local sorters = require("telescope.sorters")
local conf = require("telescope.config").values

local function open(kind, opts)
  opts = opts or {}
  require("igneous").pick(kind, opts.query, function(items, spec, choose)
    local ranks = {}
    local sorter
    if spec.metadata_order then
      for rank, item in ipairs(items) do
        ranks[item] = rank
      end
      local fuzzy = sorters.get_generic_fuzzy_sorter(opts)
      sorter = sorters.Sorter:new({
        scoring_function = function(_, prompt, line, entry)
          if fuzzy:scoring_function(prompt, line, entry) == -1 then
            return -1
          end
          return ranks[entry.value]
        end,
        highlighter = fuzzy.highlighter,
      })
    else
      sorter = conf.generic_sorter(opts)
    end
    pickers
      .new(opts, {
        prompt_title = spec.prompt,
        finder = finders.new_table({
          results = items,
          entry_maker = function(item)
            local label = spec.format_item(item)
            return { value = item, display = label, ordinal = label }
          end,
        }),
        sorter = sorter,
        attach_mappings = function(prompt_buf)
          local function select(layout)
            return function()
              local entry = state.get_selected_entry()
              actions.close(prompt_buf)
              if entry then
                vim.schedule(function()
                  choose(entry.value, nil, layout)
                end)
              end
            end
          end
          actions.select_default:replace(select())
          actions.select_horizontal:replace(select())
          actions.select_vertical:replace(select("vertical"))
          actions.select_tab:replace(select("tab"))
          return true
        end,
      })
      :find()
  end, opts.sort)
end

local exports = {}
for _, kind in ipairs({ "documents", "grep", "labels", "backlinks", "related" }) do
  exports[kind] = function(opts)
    open(kind, opts)
  end
end

return telescope.register_extension({ exports = exports })
