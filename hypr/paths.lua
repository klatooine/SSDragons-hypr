-- Where this repo is, whether it is installed (~/.config/hypr is a link) or tried
-- straight from the cloned folder.
local origin = debug.getinfo(1, "S").source:match("^@(.*)/[^/]+$") or "."

local M = {}

M.hypr = origin
M.scripts = origin .. "/scripts"
M.state = (os.getenv("XDG_STATE_HOME") or ((os.getenv("HOME") or "") .. "/.local/state")) .. "/drg"

function M.read(path)
  local f = io.open(path, "r")
  if not f then return nil end
  local text = f:read("*a")
  f:close()
  return text
end

function M.exists(path)
  local f = io.open(path, "r")
  if f then f:close() end
  return f ~= nil
end

-- Quotes a path for sh.
function M.quote(s)
  return "'" .. tostring(s):gsub("'", "'\\''") .. "'"
end

return M
