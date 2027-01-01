-- Shortcuts.
--
-- The description feeds the help (Super + H), written as
--   "Group|What it does|Keys as they are read"
-- Each of those texts is translated in i18n/. The ones without a description are
-- variants of another that has it.

local paths = require("paths")
local mail = require("mail")
local fixed = require("fixed")
local d = hl.dsp

local function bind(keys, action, description, options)
  options = options or {}
  options.description = description
  hl.bind(keys, action, options)
end

local function run(command) return d.exec_cmd(command) end
local function script(name, ...)
  return d.exec_cmd(table.concat({ paths.quote(paths.scripts .. "/" .. name), ... }, " "))
end
-- Opens or closes a panel.
local function panel(name) return d.exec_cmd("drg panel " .. name) end

local arrows = { left = "left", right = "right", up = "up", down = "down" }

-- ── Move around ────────────────────────────────────────────────────────────────
for key, side in pairs(arrows) do
  bind("SUPER + " .. key, d.focus({ direction = side }),
    key == "left" and "Move around|Another window|Super + arrows" or nil)
end
bind("ALT + Tab", function()
  hl.dispatch(d.window.cycle_next())
  hl.dispatch(d.window.alter_zorder({ mode = "top" }))
end, "Move around|Next window|Alt + Tab")

for i = 1, 10 do
  local key = tostring(i % 10)
  local first = i == 1
  bind("SUPER + " .. key, d.focus({ workspace = i }),
    first and "Move around|Go to workspace 1 to 10|Super + 1…0" or nil)
  bind("SUPER + SHIFT + " .. key, d.window.move({ workspace = i }),
    first and "Move windows|To workspace 1 to 10|Super + Shift + 1…0" or nil)
  bind("SUPER + CTRL + " .. key, d.window.move({ workspace = i, follow = false }),
    first and "Move windows|The same, without following it|Super + Ctrl + 1…0" or nil)
end

bind("SUPER + Tab", fixed.go("m+1"), "Move around|Next workspace|Super + Tab")
bind("SUPER + SHIFT + Tab", fixed.go("m-1"), "Move around|Previous workspace|Super + Shift + Tab")
bind("SUPER + comma", fixed.go("e-1"), "Move around|Previous or next workspace|Super + , or .")
bind("SUPER + period", fixed.go("e+1"))
bind("SUPER + mouse_up", fixed.go("e-1"), "Move around|The same with the mouse|Super + wheel")
bind("SUPER + mouse_down", fixed.go("e+1"))
bind("SUPER + W", panel("workspaces"), "Move around|See all the workspaces|Super + W")
bind("SUPER + U", d.workspace.toggle_special("hidden"), "Move around|Hidden workspace|Super + U")

-- ── Move windows ────────────────────────────────────────────────────────
bind("SUPER + SHIFT + left", fixed.send("r-1"),
  "Move windows|To the workspace beside|Super + Shift + arrows")
bind("SUPER + SHIFT + up", fixed.send("r-1"))
bind("SUPER + SHIFT + right", fixed.send("r+1"))
bind("SUPER + SHIFT + down", fixed.send("r+1"))
for key, side in pairs(arrows) do
  bind("SUPER + CTRL + " .. key, d.window.move({ direction = side }),
    key == "left" and "Move windows|Move on the screen|Super + Ctrl + arrows" or nil)
  bind("SUPER + ALT + " .. key, d.window.swap({ direction = side }),
    key == "left" and "Move windows|Swap two windows|Super + Alt + arrows" or nil)
end
bind("SUPER + SHIFT + U", d.window.move({ workspace = "special:hidden" }),
  "Move windows|To the hidden workspace|Super + Shift + U")
bind("SUPER + mouse:272", d.window.drag(),
  "Move windows|Move with the mouse|Super + left button", { mouse = true })
bind("SUPER + mouse:273", d.window.resize(),
  "Move windows|Resize|Super + right button", { mouse = true })

-- ── This window ─────────────────────────────────────────────────────────
bind("SUPER + Q", mail.close, "This window|Close|Super + Q")
bind("SUPER + SHIFT + Q", d.window.kill(), "This window|Force it to close|Super + Shift + Q")
bind("SUPER + T", d.window.float({ action = "toggle" }), "This window|Float|Super + T")
bind("SUPER + J", d.layout("togglesplit"), "This window|Turn the split|Super + J")
bind("SUPER + CTRL + F", d.window.fullscreen({ mode = "maximized" }), "This window|Maximize|Super + Ctrl + F")
bind("SUPER + SHIFT + F", d.window.fullscreen({ mode = "fullscreen" }),
  "This window|Full screen|Super + Shift + F")

-- ── Open ──────────────────────────────────────────────────────────────────
bind("SUPER + SPACE", panel("launcher"), "Open|Launcher and calculator|Super + Space")
bind("SUPER + A", panel("menu"), "Open|All the applications|Super + A")
bind("SUPER + Return", run("kitty"), "Open|Terminal|Super + Enter")
bind("SUPER + SHIFT + Return", d.workspace.toggle_special("terminal"),
  "Open|Drop-down terminal|Super + Shift + Enter")
bind("SUPER + B", run("xdg-open 'https://'"), "Open|Browser|Super + B")
bind("SUPER + F", run("thunar"), "Open|Files|Super + F")
bind("SUPER + E", mail.show, "Open|Thunderbird|Super + E")
bind("SUPER + D", run("discord"), "Open|Discord|Super + D")
bind("SUPER + C", run("claude-desktop"), "Open|Claude|Super + C")
bind("SUPER + G", run("drg-web whatsapp"), "Open|WhatsApp|Super + G")
bind("SUPER + M", run("drg-music"), "Open|Apple Music|Super + M")
bind("SUPER + SHIFT + M", panel("system"), "Open|What the computer is doing|Super + Shift + M")

-- ── System ────────────────────────────────────────────────────────────────
bind("SUPER + Escape", panel("power"), "System|Power menu|Super + Esc")
bind("CTRL + ALT + L", run("drg lock"), "System|Lock|Ctrl + Alt + L")
bind("SUPER + SHIFT + N", panel("notices"), "System|Notifications|Super + Shift + N")
bind("SUPER + CTRL + N", run("drg panel quiet"), "System|Do not disturb|Super + Ctrl + N")
bind("SUPER + ALT + V", panel("clipboard"), "System|Clipboard|Super + Alt + V")
bind("SUPER + N", run("drg night-light toggle"), "System|Night light|Super + N")
bind("SUPER + SHIFT + SPACE", panel("themes"), "System|Change the wallpaper|Super + Shift + Space")
bind("SUPER + CTRL + T", run("drg theme next"), "System|Change the theme|Super + Ctrl + T")
bind("SUPER + V", panel("sound"), "System|Sound|Super + V")
bind("SUPER + CTRL + G", run("drg game toggle"), "System|Game mode|Super + Ctrl + G")
bind("SUPER + SHIFT + O", panel("settings"), "System|Quick settings|Super + Shift + O")
bind("SUPER + H", panel("help"), "System|This help|Super + H")
bind("CTRL + ALT + Delete", run("drg logout"), "System|Log out|Ctrl + Alt + Del")

-- ── Screenshots ───────────────────────────────────────────────────────────────
bind("SUPER + SHIFT + S", run("drg capture annotate"), "Screenshots|Capture and annotate|Super + Shift + S")
bind("SUPER + F6", run("drg capture screen"), "Screenshots|Whole screen|Super + F6")
bind("SUPER + SHIFT + F6", run("drg capture area"), "Screenshots|An area|Super + Shift + F6")
bind("ALT + F6", run("drg capture window"), "Screenshots|Active window|Alt + F6")
bind("SUPER + SHIFT + T", run("drg capture text"), "Screenshots|Copy the text of an area|Super + Shift + T")
bind("SUPER + SHIFT + R", run("drg capture record"), "Screenshots|Record the screen, and stop|Super + Shift + R")
bind("SUPER + Print", run("drg capture screen"))
bind("SUPER + SHIFT + Print", run("drg capture area"))
bind("ALT + Print", run("drg capture window"))

-- ── Media keys (with the screen locked too) ──────────────────
local once = { locked = true }
local repeats = { locked = true, repeating = true }
local function with(base) return { locked = base.locked, repeating = base.repeating } end

bind("XF86AudioRaiseVolume", run("wpctl set-volume -l 1 @DEFAULT_AUDIO_SINK@ 5%+"), nil, with(repeats))
bind("XF86AudioLowerVolume", run("wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-"), nil, with(repeats))
bind("ALT + XF86AudioRaiseVolume", run("wpctl set-volume -l 1 @DEFAULT_AUDIO_SINK@ 1%+"), nil, with(repeats))
bind("ALT + XF86AudioLowerVolume", run("wpctl set-volume @DEFAULT_AUDIO_SINK@ 1%-"), nil, with(repeats))
bind("XF86AudioMute", run("wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle"), nil, with(once))
bind("XF86AudioMicMute", run("wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle"), nil, with(once))
bind("XF86AudioPlay", run("playerctl play-pause"), nil, with(once))
bind("XF86AudioPause", run("playerctl play-pause"), nil, with(once))
bind("XF86AudioNext", run("playerctl next"), nil, with(once))
bind("XF86AudioPrev", run("playerctl previous"), nil, with(once))

bind("XF86MonBrightnessUp", script("brightness.sh", "5%+"), nil, with(repeats))
bind("XF86MonBrightnessDown", script("brightness.sh", "5%-"), nil, with(repeats))
bind("XF86KbdBrightnessUp", run("brightnessctl -d '*kbd_backlight' set 10%+"), nil, with(repeats))
bind("XF86KbdBrightnessDown", run("brightnessctl -d '*kbd_backlight' set 10%-"), nil, with(repeats))
