local theme = require("theme")

hl.config({
  general = {
    layout = "dwindle",
    gaps_in = theme.gap // 2,
    gaps_out = theme.gap,
    border_size = theme.border,
    col = { active_border = theme.active_border, inactive_border = theme.inactive_border },
    resize_on_border = true,
    allow_tearing = theme.game, -- games only, see rules.lua
  },
  decoration = {
    rounding = theme.corner,
    rounding_power = theme.curve, -- 1 = straight cut, 2 = circle
    shadow = {
      enabled = theme.shadow,
      range = theme.shadow_range,
      render_power = 3,
      color = theme.shadow_active,
      color_inactive = theme.shadow_inactive,
    },
    blur = { enabled = theme.blur, size = 6, passes = 2, new_optimizations = true, popups = false },
  },
  dwindle = { preserve_split = true },
  misc = {
    background_color = theme.background,
    force_default_wallpaper = 0,
    disable_hyprland_logo = true,
    disable_splash_rendering = true,
    font_family = theme.font,
    middle_click_paste = false,
    mouse_move_enables_dpms = true,
    key_press_enables_dpms = true,
    allow_session_lock_restore = true,
    on_focus_under_fullscreen = 2,
  },
  xwayland = { force_zero_scaling = true },
  ecosystem = { no_update_news = true },
  animations = { enabled = theme.animated },
})

-- Each theme moves in its own way, unless the settings say otherwise.
hl.curve("smooth", { type = "bezier", points = { { 0.22, 1 }, { 0.36, 1 } } })
hl.curve("leave", { type = "bezier", points = { { 0.4, 0 }, { 1, 1 } } })

local pace = (({ smooth = 1, fast = 0.6, sharp = 0.3 })[theme.motion] or 1) / theme.speed
local sharp = theme.motion == "sharp"
-- "popin 100%" is born at its full size: it only fades.
local appear = ({ pop = { "popin 80%", "popin 85%" }, slide = { "slide", "slide" }, fade = { "popin 100%", "popin 100%" } })[theme.entrance]
  or (sharp and { "popin 100%", "popin 100%" } or { "popin 92%", "popin 95%" })
local travel = ({ slide = "slide", vertical = "slidevert", fade = "fade" })[theme.travel] or (sharp and "fade" or "slide")

local function move(what, time, curve, style)
  hl.animation({ leaf = what, enabled = true, speed = time * pace, bezier = curve, style = style })
end

move("global", 4, "smooth")
move("windowsIn", 3.5, "smooth", appear[1])
move("windowsOut", 2, "leave", appear[2])
move("windowsMove", 3.5, "smooth")
move("border", 5, "smooth")
move("fade", 2.5, "smooth")
move("layersIn", 2.5, "smooth", "fade")
move("layersOut", 1.5, "leave", "fade")
move("workspaces", 4, "smooth", travel)
move("specialWorkspace", 3.5, "smooth", "slidevert")
