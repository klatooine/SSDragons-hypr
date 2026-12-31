-- Picks the profile of the computer: first by name (hosts/<name>.lua), then by
-- model (any MacBook) and, if it knows neither, the generic one.
local paths = require("paths")

local name = (paths.read("/etc/hostname") or ""):match("^%s*(%S+)")
name = name and name:lower() or ""
local model = paths.read("/sys/class/dmi/id/product_name") or ""

local profile = "generic"
if name:match("^[%w_-]+$") and paths.exists(paths.hypr .. "/hosts/" .. name .. ".lua") then
  profile = name
elseif model:find("MacBook", 1, true) then
  profile = "macbook"
end

return require("hosts." .. profile)
