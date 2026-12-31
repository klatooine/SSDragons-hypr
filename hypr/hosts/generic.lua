-- For any computer without a profile of its own: automatic resolution and scale.
-- To give it one, copy this file as hosts/<name-of-the-computer>.lua
local M = {}

function M.monitors()
  hl.monitor({ output = "", mode = "preferred", position = "auto", scale = "auto" })
end

return M
