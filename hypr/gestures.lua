-- The swipes on the touchpad. Without one, none of this ever fires. What each one does is
-- chosen in Settings, Touchpad. Pinching is left to the applications.

local d = hl.dsp

-- Hyprland stops the shortcuts under the lock screen, but not these. "drg lock" writes down
-- which process it is, and it is there for as long as the lock.
local function locked()
  local dir, session = os.getenv("XDG_RUNTIME_DIR"), os.getenv("WAYLAND_DISPLAY")
  if not dir or not session then return false end
  local paths = require("paths")
  local pid = (paths.read(dir .. "/drg/lock-" .. session:gsub("/", "_")) or ""):match("^%d+$")
  return pid ~= nil and (paths.read("/proc/" .. pid .. "/comm") or ""):match("^drg%s*$") ~= nil
end

local function panel(name) return function() hl.dispatch(d.exec_cmd("drg panel " .. name)) end end
local function dispatch(action) return function() hl.dispatch(action) end end

local jobs = {
  apps = panel("menu"),
  workspaces = panel("workspaces"),
  launcher = panel("launcher"),
  notices = panel("notices"),
  settings = panel("settings"),
  terminal = dispatch(d.workspace.toggle_special("terminal")),
  fullscreen = dispatch(d.window.fullscreen({ mode = "fullscreen" })),
  close = function() require("mail").close() end,
  maximize = function()
    -- The drop-down terminal, or whatever hidden workspace is in view, goes away instead.
    local shown = hl.get_active_special_workspace()
    if shown then
      hl.dispatch(d.workspace.toggle_special((shown.name:gsub("^special:", ""))))
    else
      hl.dispatch(d.window.fullscreen({ mode = "maximized" }))
    end
  end,
}

-- Done when the fingers lift. Taking them back first cancels it.
local ENOUGH = 40
local function swipe(fingers, direction, job)
  local axis = (direction == "up" or direction == "down") and "y" or "x"
  local way = (direction == "up" or direction == "left") and -1 or 1
  local moved = 0
  hl.gesture({ fingers = fingers, direction = direction, action = {
    start = function() moved = 0 end,
    update = function(e) moved = moved + e.delta[axis] * way end, -- the first movement too
    finish = function(e)
      if not e.cancelled and moved >= ENOUGH and not locked() then job() end
    end,
  } })
end

-- This one follows the fingers. Its settings are in input.lua.
hl.gesture({ fingers = 3, direction = "horizontal", action = "workspace" })

for name, job in pairs(require("theme").gestures) do
  local fingers, direction = name:match("^(%a+)_(%a+)$")
  if jobs[job] then swipe(fingers == "three" and 3 or 4, direction, jobs[job]) end
end
