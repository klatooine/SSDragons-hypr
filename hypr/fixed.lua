-- Fixed monitors: they keep what they have while the workspaces change on the others.
-- Which ones, in Settings, Screen.
--
-- Each one shows a workspace of its own, with a name instead of a number, and 1 to 10
-- live on the rest. While one is unplugged its windows wait in that workspace, and with
-- no other monitor plugged in, a fixed one works like any other.

local d = hl.dsp
local NUMBERS = 10
local fixed = {}

-- The name of its workspace, by the name of the monitor in the settings.
local names = {}
for _, key in ipairs(require("theme").fixed_screens) do
  names[key] = "fixed-" .. key:gsub("[^%w]+", "-")
  hl.workspace_rule({ workspace = "name:" .. names[key], monitor = key, default = true })
end
local any = next(names) ~= nil

local function name_of(monitor)
  return names[monitor.name] or names["desc:" .. monitor.description]
end

-- The monitor whose workspaces change: of several, the last one in use.
local last
local function free()
  local first
  for _, m in ipairs(hl.get_monitors()) do
    if not name_of(m) then
      if m.name == last then return m end
      first = first or m
    end
  end
  return first
end

-- Where the workspaces are changed from a fixed one; nil if that is right here.
local function elsewhere()
  local here = any and hl.get_active_monitor()
  if here and name_of(here) then return free() end
end

-- Keeps new workspaces away from the fixed monitors, wherever they are asked for.
local homes = {}
local function settle_numbers(main)
  for n = 1, NUMBERS do
    local w = hl.get_workspace(tostring(n))
    local home = w and w.monitor and not name_of(w.monitor) and w.monitor.name or main.name
    if homes[n] ~= home then
      homes[n] = home
      hl.workspace_rule({ workspace = tostring(n), monitor = home })
    end
  end
end

local function move_windows(from, to)
  for _, w in ipairs(from:get_windows()) do
    hl.dispatch(d.window.move({ window = w, workspace = to, follow = false }))
  end
end

local function settle()
  local main = any and free()
  if not main then return end
  settle_numbers(main)
  for _, m in ipairs(hl.get_monitors()) do
    local name = name_of(m)
    if name then
      local own, shown = "name:" .. name, m.active_workspace
      if shown and shown.name ~= name then
        -- Just chosen as fixed: it keeps the windows it is showing.
        local new = not hl.get_workspace(own)
        m:set_workspace(own)
        if new then move_windows(shown, own) end
      end
      for _, w in ipairs(hl.get_workspaces()) do
        if w.id and w.monitor and w.monitor.name == m.name and w.windows > 0 then
          hl.dispatch(d.workspace.move({ workspace = w, monitor = main.name }))
        end
      end
    end
  end
end

-- The ones that are no longer fixed: their windows go to the first free number.
local function release()
  local kept = {}
  for _, name in pairs(names) do kept[name] = true end
  for _, w in ipairs(hl.get_workspaces()) do
    if w.name:find("^fixed%-") and not kept[w.name] then
      local n = 1
      while hl.get_workspace(tostring(n)) do n = n + 1 end
      local monitor, shown = w.monitor, w.active
      if shown and monitor then monitor:set_workspace(tostring(n)) end
      move_windows(w, tostring(n))
    end
  end
end

-- A moment later, all at once: these events come halfway through the changes.
local waiting = false
local function soon()
  if waiting then return end
  waiting = true
  hl.timer(function()
    waiting = false
    settle()
  end, { timeout = 20, type = "oneshot" })
end

hl.on("config.reloaded", function()
  hl.timer(function()
    release()
    settle()
  end, { timeout = 20, type = "oneshot" })
end)
if any then
  hl.on("monitor.added", soon)
  hl.on("monitor.removed", soon)
  -- A swipe on the touchpad would also change a fixed one.
  hl.on("workspace.active", soon)
  hl.on("monitor.focused", function(m)
    if m and not name_of(m) and m.name ~= last then
      last = m.name
      soon()
    end
  end)
end

-- For the shortcuts: "m+1", "r-1"... counted on the monitor whose workspaces change.
function fixed.go(step)
  return function()
    local main = elsewhere()
    if main then hl.dispatch(d.focus({ monitor = main.name })) end
    hl.dispatch(d.focus({ workspace = any and step:gsub("^e", "m") or step }))
  end
end

-- The active window, to the workspace beside; from a fixed monitor, to the one in view on the other.
function fixed.send(step)
  return function()
    local main = elsewhere()
    hl.dispatch(d.window.move({ workspace = main and main.active_workspace or step }))
  end
end

return fixed
