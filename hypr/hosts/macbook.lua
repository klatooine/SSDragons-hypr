-- 15" MacBook Pro from 2015 (Intel Iris Pro graphics).
local M = {}

function M.monitors()
  hl.monitor({ output = "eDP-1", mode = "preferred", position = "0x0", scale = 2 })
  -- External monitors: at their own resolution, to the right.
  hl.monitor({ output = "", mode = "preferred", position = "auto", scale = "auto" })
end

function M.settings()
  hl.config({
    -- No shadows: on the Retina screen that is what spares the graphics card most.
    decoration = { shadow = { enabled = false } },
    input = {
      touchpad = {
        tap_to_click = true,
        clickfinger_behavior = true, -- two fingers = right button, as in macOS
        scroll_factor = 0.6,
      },
    },
  })
end

return M
