-- What the theme decides: shape of the windows, borders, colors and motion.
-- "drg apply" generates it from themes/<name>/theme.toml and your settings.
local paths = require("paths")

-- The Space theme, for a first start or if the file was deleted: there is always a desktop.
local theme = {
  id = "space", keyboard = "us", font = "Nunito", background = "rgba(0a2120ff)",
  gap = 14, border = 2, active_border = "rgba(bda8ffff)", inactive_border = "rgba(2d5f5bff)",
  corner = 16, curve = 2.4, game = false,
  shadow = true, shadow_range = 18, shadow_active = "rgba(00000066)", shadow_inactive = "rgba(00000066)",
  blur = false, motion = "smooth", animated = true, speed = 1, entrance = "theme", travel = "theme",
  screens = {}, fixed_screens = {}, swapped_keyboards = {}, invert_mouse_scroll = true,
  mouse_speed = 0, mouse_acceleration = true, left_handed = false, touchpads = {}, shortcuts = {},
  gestures = {
    three_up = "apps", three_down = "workspaces", four_up = "maximize", four_down = "terminal",
    four_left = "nothing", four_right = "nothing",
  },
}

-- One written by an older version lacks the latest, and only that comes from above. It
-- happens while an update is halfway: Hyprland reloads as soon as these files change.
local ok, chosen = pcall(dofile, paths.state .. "/theme.lua")
if ok and type(chosen) == "table" then
  for key, value in pairs(chosen) do theme[key] = value end
end

return theme
