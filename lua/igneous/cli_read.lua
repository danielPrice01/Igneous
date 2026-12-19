--- Run a bounded, read-only CLI request. Return its job for cancellation.
return function(args, limit, done)
  local output, size = {}, 0
  local ok, process = pcall(
    vim.system,
    args,
    {
      timeout = 10000,
      stderr = false,
      stdout = function(err, chunk)
        if err then
          size = limit + 1
        elseif chunk then
          size = size + #chunk
          if size <= limit then
            output[#output + 1] = chunk
          end
        end
      end,
    },
    vim.schedule_wrap(function(result)
      done(result.code == 0 and size <= limit and table.concat(output) or nil)
    end)
  )
  if ok then
    return process
  end
  done(nil)
end
