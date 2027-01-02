hl.config({
  input = {
    kb_layout = require("theme").keyboard,
    natural_scroll = require("theme").invert_mouse_scroll, -- the mouse; the touchpad has its own
    sensitivity = require("theme").mouse_speed,
    -- With acceleration it is left out: Hyprland refuses an empty one.
    accel_profile = not require("theme").mouse_acceleration and "flat" or nil,
    left_handed = require("theme").left_handed,
    follow_mouse = 1,
    repeat_delay = 300,
    repeat_rate = 40,
    touchpad = {
      natural_scroll = true,
      disable_while_typing = true,
      tap_to_click = true,
    },
  },
  gestures = { -- which ones there are: gestures.lua
    workspace_swipe_distance = 300,
    workspace_swipe_create_new = true,
  },
  binds = {
    workspace_back_and_forth = false,
    allow_workspace_cycles = true,
  },
})

-- The speed, the acceleration and the buttons above are those of the mouse.
for _, name in ipairs(require("theme").touchpads) do
  hl.device({ name = name, sensitivity = 0, accel_profile = "adaptive", left_handed = false })
end

-- The key next to the 1 and the one next to the left Shift, swapped on the Apple
-- keyboard. The option is ours: system/xkb.
for _, name in ipairs(require("theme").swapped_keyboards) do
  hl.device({ name = name, kb_layout = require("theme").keyboard, kb_options = "drg:swap_mac_keys" })
end
